//! cam-sheets.js (0.17.0): the pure parts of the sheet-nest to G-code path: [`loop_to_prims`] (a closed polyline with bulges to
//! arcs and lines), [`bbox_exact`] and [`layer_texts`] (the writer's own TEXT / MTEXT of a layer). `sheetsFromDxf` needs the nest
//! module's outline reader, and `sheetPrograms` / `sheetsGcode` need `generateProgram`; neither is ported here.

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use serde_json::Value;

fn nn(v: Option<&Value>) -> f64 {
    jv::as_num(v).unwrap_or(f64::NAN)
}

/// `loopToPrims(pts)`: a closed polyline with bulges (`[{x, y, b?}]`) to arcs and lines (counter-clockwise when the polyline is).
pub fn loop_to_prims(pts: &[Value]) -> Vec<Value> {
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % n)) else { continue };
        let (ax, ay) = (nn(a.get("x")), nn(a.get("y")));
        let (bx, by) = (nn(b.get("x")), nn(b.get("y")));
        let (s, e) = ([ax, ay], [bx, by]);
        let d = js::hypot2(e[0] - s[0], e[1] - s[1]);
        if d < 1e-9 {
            continue;
        }
        let bu = if jv::truthy(a.get("b")) { nn(a.get("b")) } else { 0.0 };
        if bu.abs() < 1e-12 {
            out.push(o::line(s, e));
            continue;
        }
        let half = d / 2.0;
        let r = half * (1.0 + bu * bu) / (2.0 * bu.abs());
        let off = half * (1.0 - bu * bu) / (2.0 * bu);
        let (mx, my) = ((s[0] + e[0]) / 2.0, (s[1] + e[1]) / 2.0);
        let (nx, ny) = (-(e[1] - s[1]) / d, (e[0] - s[0]) / d);
        let c = [mx + nx * off, my + ny * off];
        out.push(o::arc(c, r, js::atan2(s[1] - c[1], s[0] - c[0]), 4.0 * js::atan(bu), Some(s), Some(e)));
    }
    out
}

/// The box of a set of loops (`{x0, y0, x1, y1}`).
#[derive(Clone, Copy, Debug)]
pub struct Box2 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `bboxExact(loops)`: a bulged segment can swing outside its end points, so the arcs are sampled for the box.
pub fn bbox_exact(loops: &[Vec<Value>]) -> Box2 {
    let mut b = Box2 { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    for l in loops {
        for p in loop_to_prims(l) {
            for q in o::sample_prim(&p, 0.05, f64::INFINITY) {
                b.x0 = js::min(b.x0, q[0]);
                b.y0 = js::min(b.y0, q[1]);
                b.x1 = js::max(b.x1, q[0]);
                b.y1 = js::max(b.y1, q[1]);
            }
        }
    }
    b
}

/// A TEXT / MTEXT entity of a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfText {
    /// `TEXT` or `MTEXT`.
    pub kind: String,
    /// The layer, upper-cased.
    pub layer: String,
    pub x: f64,
    pub y: f64,
    pub s: String,
}

/// `parseInt(s.trim(), 10)`: the leading integer, NaN when there is none.
fn parse_int10(s: &str) -> f64 {
    let t = js::trim(s);
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = digits.parse::<f64>().unwrap_or(f64::NAN);
    if neg { -v } else { v }
}

/// Split at `\r\n`, `\r` or `\n`.
fn split_lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let (mut start, mut i) = (0usize, 0usize);
    while i < b.len() {
        match b.get(i) {
            Some(b'\r') => {
                out.push(text.get(start..i).unwrap_or(""));
                if b.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            Some(b'\n') => {
                out.push(text.get(start..i).unwrap_or(""));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(text.get(start..).unwrap_or(""));
    out
}

struct Cur {
    kind: Option<String>,
    layer: String,
    x: f64,
    y: f64,
    s: String,
}

/// `layerTexts(text, layer)`: TEXT / MTEXT of a layer (ASCII DXF, the writer's own text), in file order.
pub fn layer_texts(text: &str, layer: &str) -> Vec<DxfText> {
    let lines = split_lines(text);
    let mut out: Vec<Cur> = Vec::new();
    let mut cur: Option<Cur> = None;
    let mut i = 0;
    while i + 1 < lines.len() {
        let c = parse_int10(lines.get(i).copied().unwrap_or(""));
        let v = js::trim(lines.get(i + 1).copied().unwrap_or(""));
        if !c.is_finite() {
            break;
        }
        if c == 0.0 {
            if let Some(k) = cur.take() {
                if k.kind.is_some() {
                    out.push(k);
                }
            }
            cur = Some(Cur {
                kind: if v == "TEXT" || v == "MTEXT" { Some(v.to_string()) } else { None },
                layer: String::new(),
                x: 0.0,
                y: 0.0,
                s: String::new(),
            });
            i += 2;
            continue;
        }
        if let Some(k) = cur.as_mut() {
            if k.kind.is_some() {
                match c as i64 {
                    8 => k.layer = js::upper(v),
                    10 => k.x = js::str_num(v),
                    20 => k.y = js::str_num(v),
                    1 => k.s = v.to_string(),
                    _ => {}
                }
            }
        }
        i += 2;
    }
    if let Some(k) = cur {
        if k.kind.is_some() {
            out.push(k);
        }
    }
    out.into_iter()
        .filter(|e| e.layer == layer)
        .map(|e| DxfText { kind: e.kind.unwrap_or_default(), layer: e.layer, x: e.x, y: e.y, s: e.s })
        .collect()
}
