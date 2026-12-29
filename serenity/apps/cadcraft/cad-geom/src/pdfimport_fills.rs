//! pdfimport-fills.js (0.17.0): PDFIMPORT's shaded and patterned fills. [`hatch_from_shading`]: an axial or radial shading
//! (pdf_vector.rs) -> the fields of a gradient hatch over `loops` (two colors, angle, centered; a ramp with more colors, a shorter
//! axis or an off-center circle is kept as color stops). [`hatch_from_cell`]: a tiling pattern that is not a set of unbroken lines,
//! by what its cell holds: dots -> DOTS at their spacing; lines and curves -> a pattern of its own made from the cell's pieces.
//!
//! The JS returns `null` for an unusable fill; `gradFields` returns `{}` for a gradient it cannot clean, which is `Some(None)` here.
//! A shading with no stops (the JS throws) gives None.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

use crate::hatch_gradient::grad_fields;
use crate::hatch_tiles_pdf::{Family, Tile, tile_lines};
use crate::pdf_vector::{CellOut, Mat, Pattern, Shading};
use cc_cad::js;
use serde_json::{Value, json};
use std::collections::HashSet;

const DOT_PITCH: f64 = 1.5875;
const GRID: f64 = 16.0;
const MAX_EDGES: usize = 40;
const MAX_DRAWN: f64 = 4000.0;

/// `gradFields(g)`: the first color and the extended-data rows of the gradient hatch, or nothing (`{}`) when it cleans to nothing.
pub type GradHatch = Option<(String, Vec<(i64, String)>)>;

struct BBox {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    diag: f64,
}
fn box_of(loops: &[Vec<f64>]) -> BBox {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in loops {
        let mut i = 0;
        while i + 1 < l.len() {
            x0 = js::min(x0, l[i]);
            x1 = js::max(x1, l[i]);
            y0 = js::min(y0, l[i + 1]);
            y1 = js::max(y1, l[i + 1]);
            i += 2;
        }
    }
    BBox { x0, y0, x1, y1, diag: js::hypot(x1 - x0, y1 - y0) }
}
fn rgb(h: &str) -> [f64; 3] {
    let part = |i: usize| -> f64 {
        h.get(i..(i + 2).min(h.len()))
            .and_then(|s| if s.is_empty() { None } else { i64::from_str_radix(s, 16).ok() })
            .map_or(f64::NAN, |v| v as f64)
    };
    [part(1), part(3), part(5)]
}
fn hex2(v: f64) -> String {
    let s = if v.is_nan() {
        "NaN".to_string()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if v < 0.0 {
        format!("-{:x}", (-v) as u64)
    } else {
        format!("{:x}", v as u64)
    };
    if s.len() < 2 { format!("0{s}") } else { s }
}
/// `mix(a, b, k)`: the color `k` of the way from `a` to `b`.
pub fn mix(a: &str, b: &str, k: f64) -> String {
    let (ra, rb) = (rgb(a), rgb(b));
    let mut s = String::from("#");
    for i in 0..3 {
        s.push_str(&hex2(js::round(ra[i] + (rb[i] - ra[i]) * k)));
    }
    s
}

/// `fewStops(stops)`: the ramp as few stops as hold it within 8 levels of 255 (at most 16).
pub fn few_stops(stops: &[(f64, String)]) -> Vec<(f64, String)> {
    let off = |keep: &[usize]| -> (f64, i64) {
        let (mut worst, mut at) = (0.0f64, -1i64);
        for i in 0..stops.len() {
            let mut k = 1;
            while k + 1 < keep.len() && stops[keep[k]].0 < stops[i].0 {
                k += 1;
            }
            let (a, b) = (&stops[keep[k - 1]], &stops[keep[k]]);
            let u = if b.0 > a.0 { js::max(0.0, js::min(1.0, (stops[i].0 - a.0) / (b.0 - a.0))) } else { 0.0 };
            let (m, s) = (rgb(&mix(&a.1, &b.1, u)), rgb(&stops[i].1));
            let d = js::max_of((0..3).map(|j| (m[j] - s[j]).abs()));
            if d > worst {
                worst = d;
                at = i as i64;
            }
        }
        (worst, at)
    };
    let mut keep: Vec<usize> = vec![0, stops.len() - 1];
    loop {
        let (worst, at) = off(&keep);
        if worst <= 8.0 || at < 0 || keep.len() >= 16 || keep.contains(&(at as usize)) {
            break;
        }
        keep.push(at as usize);
        keep.sort_unstable();
    }
    keep.iter().map(|&i| stops[i].clone()).collect()
}

fn stops_json(s: &[(f64, String)]) -> Value {
    Value::Array(s.iter().map(|(t, c)| json!([t, c])).collect())
}

/// `hatchFromShading(shading, m, loops)`: None for `null`; `Some(None)` for `{}`.
pub fn hatch_from_shading(shading: Option<&Shading>, m: &Mat, loops: &[Vec<f64>]) -> Option<GradHatch> {
    let shading = shading?;
    if loops.is_empty() || shading.stops.is_empty() {
        return None;
    }
    let p = |q: [f64; 2]| [m[0] * q[0] + m[2] * q[1] + m[4], m[1] * q[0] + m[3] * q[1] + m[5]];
    let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
    let (a, b) = (p(shading.p0), p(shading.p1));
    let ramp = few_stops(&shading.stops);
    let first = ramp[0].1.clone();
    let last = ramp[ramp.len() - 1].1.clone();
    let bx = box_of(loops);
    if !(bx.x1 > bx.x0) || !(bx.y1 > bx.y0) {
        return None;
    }
    if shading.kind == "radial" {
        let grows = shading.r1 >= shading.r0;
        let c = if grows { b } else { a };
        let r = js::max(shading.r0, shading.r1) * k;
        let r0 = js::min(shading.r0, shading.r1) * k;
        if !(r > 0.0) {
            return None;
        }
        let out: Vec<(f64, String)> = if grows { ramp.clone() } else { ramp.iter().map(|(t, c)| (1.0 - t, c.clone())).rev().collect() };
        let inner = out[0].1.clone();
        let rim = out[out.len() - 1].1.clone();
        let centred = js::hypot(c[0] - (bx.x0 + bx.x1) / 2.0, c[1] - (bx.y0 + bx.y1) / 2.0) <= 0.03 * bx.diag;
        if centred && out.len() == 2 && r0 <= 0.05 * r && r >= 0.45 * bx.diag {
            return Some(grad_fields(&json!({ "n": "SPHERICAL", "a": 0, "c": 1, "o": 0, "t": 1, "c1": rim, "c2": inner })));
        }
        let mut s: Vec<(f64, String)> = out.iter().map(|(t, col)| ((r0 + (r - r0) * t) / r, col.clone())).collect();
        if s[0].0 > 1e-6 {
            s.insert(0, (0.0, inner));
        }
        s.truncate(16);
        return Some(grad_fields(
            &json!({ "f": "radial", "s": stops_json(&s), "a": 0, "rad": { "cx": (c[0] - bx.x0) / (bx.x1 - bx.x0), "cy": (c[1] - bx.y0) / (bx.y1 - bx.y0), "r": r / (bx.diag / 2.0) } }),
        ));
    }
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = js::hypot(dx, dy);
    if !(len > 0.0) {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let (mut u0, mut u1) = (f64::INFINITY, f64::NEG_INFINITY);
    for l in loops {
        let mut i = 0;
        while i + 1 < l.len() {
            let u = l[i] * ux + l[i + 1] * uy;
            u0 = js::min(u0, u);
            u1 = js::max(u1, u);
            i += 2;
        }
    }
    let span = u1 - u0;
    let ua = a[0] * ux + a[1] * uy;
    let whole = (ua - u0).abs() <= 0.08 * span && (ua + len - u1).abs() <= 0.08 * span;
    if whole && ramp.len() == 2 {
        return Some(grad_fields(&json!({ "n": "LINEAR", "a": uy.atan2(ux), "c": 1, "o": 0, "t": 1, "c1": first, "c2": last })));
    }
    let color_at_u = |u: f64| -> String {
        let t = (u - ua) / len;
        if t <= ramp[0].0 {
            return first.clone();
        }
        for i in 1..ramp.len() {
            if t <= ramp[i].0 {
                let d = ramp[i].0 - ramp[i - 1].0;
                return mix(&ramp[i - 1].1, &ramp[i].1, (t - ramp[i - 1].0) / (if d == 0.0 || d.is_nan() { 1.0 } else { d }));
            }
        }
        last.clone()
    };
    let mut s: Vec<(f64, String)> = vec![(0.0, color_at_u(u0))];
    for (t, col) in &ramp {
        let at = (ua + t * len - u0) / span;
        if at > 1e-6 && at < 1.0 - 1e-6 {
            s.push((at, col.clone()));
        }
    }
    s.push((1.0, color_at_u(u1)));
    if s.len() > 16 {
        let l = s[s.len() - 1].clone();
        s.truncate(15);
        s.push(l);
    }
    Some(grad_fields(&json!({ "f": "linear", "s": stops_json(&s), "a": uy.atan2(ux) })))
}

/// `gridEdges(segs, box, xs, ys, flip)`: the cell's short pieces with as little detail as the grid can hold.
pub fn grid_edges(segs: &[[f64; 4]], bx: &[f64; 4], xs: f64, ys: f64, flip: bool) -> Vec<[f64; 4]> {
    let (gx, gy) = (xs / GRID, ys / GRID);
    let snap =
        |x: f64, y: f64| -> [f64; 2] { [js::round((x - bx[0]) / gx), js::round((y - bx[1]) / gy) * (if flip { -1.0 } else { 1.0 })] };
    let mut runs: Vec<Vec<[f64; 2]>> = Vec::new();
    for s in segs {
        let (ax, ay, bx2, by2) = (s[0], s[1], s[2], s[3]);
        match runs.last_mut() {
            Some(r) if r.last().is_some_and(|l| js::hypot(l[0] - ax, l[1] - ay) < 1e-6) => r.push([bx2, by2]),
            _ => runs.push(vec![[ax, ay], [bx2, by2]]),
        }
    }
    fn thin(pts: &[[f64; 2]], gx: f64, gy: f64) -> Vec<[f64; 2]> {
        if pts.len() < 3 {
            return pts.to_vec();
        }
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = js::hypot(dx, dy);
        let (mut worst, mut at) = (0.0f64, 0usize);
        for i in 1..pts.len() - 1 {
            let d = if l > 1e-9 {
                ((pts[i][0] - a[0]) * dy - (pts[i][1] - a[1]) * dx).abs() / l
            } else {
                js::hypot(pts[i][0] - a[0], pts[i][1] - a[1])
            };
            if d > worst {
                worst = d;
                at = i;
            }
        }
        if worst <= 0.6 * js::min(gx, gy) {
            vec![a, b]
        } else {
            let mut left = thin(&pts[..=at], gx, gy);
            left.pop();
            left.extend(thin(&pts[at..], gx, gy));
            left
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut edges = Vec::new();
    for r in &runs {
        let q: Vec<[f64; 2]> = thin(r, gx, gy).iter().map(|p| snap(p[0], p[1])).collect();
        for i in 1..q.len() {
            let ([x1, y1], [x2, y2]) = (q[i - 1], q[i]);
            let n = js::num_to_string;
            let key = if x1 < x2 || (x1 == x2 && y1 < y2) {
                format!("{},{},{},{}", n(x1), n(y1), n(x2), n(y2))
            } else {
                format!("{},{},{},{}", n(x2), n(y2), n(x1), n(y1))
            };
            if (x1 == x2 && y1 == y2) || seen.contains(&key) {
                continue;
            }
            seen.insert(key);
            edges.push([x1, y1, x2, y2]);
        }
    }
    edges
}

/// `linesOver(fams, diag)`: about how many lines the families would draw over a box of diagonal `diag`.
pub fn lines_over(fams: &[Family], diag: f64) -> f64 {
    fams.iter().fold(0.0, |s, f| s + diag / (if f.dy == 0.0 || f.dy.is_nan() { diag } else { f.dy.abs() }))
}

/// What `hatchFromCell` makes.
#[derive(Clone, Debug, PartialEq)]
pub enum CellHatch {
    /// `{ kind: 'dots', fields: { solid: false, pattern: 'DOTS', pscale, pangle: 0, piso: true, ox, oy } }`
    Dots { pscale: f64, ox: f64, oy: f64 },
    /// `{ kind: 'custom', fields: { solid: false, pattern: 'PDF-CELL<n>', pscale: 1, pangle: 0, patlines } }`
    Custom { pattern: String, patlines: Vec<Family> },
}

/// `hatchFromCell(pattern, m, loops, n)`: None for `null` (too dense, a picture, unknown).
pub fn hatch_from_cell(pattern: Option<&Pattern>, m: &Mat, loops: &[Vec<f64>], n: f64) -> Option<CellHatch> {
    let cell: &CellOut = pattern?.cell.as_ref()?;
    if loops.is_empty() {
        return None;
    }
    let mm = cell.m;
    let t = [
        m[0] * mm[0] + m[2] * mm[1],
        m[1] * mm[0] + m[3] * mm[1],
        m[0] * mm[2] + m[2] * mm[3],
        m[1] * mm[2] + m[3] * mm[3],
        m[0] * mm[4] + m[2] * mm[5] + m[4],
        m[1] * mm[4] + m[3] * mm[5] + m[5],
    ];
    let (sx, sy) = (js::hypot(t[0], t[1]), js::hypot(t[2], t[3]));
    if !(sx > 0.0) || !(sy > 0.0) || !(cell.xs > 0.0) || !(cell.ys > 0.0) {
        return None;
    }
    let diag = box_of(loops).diag;
    let marks = cell.marks.marks;
    if marks == "dots" {
        let count = js::max(1.0, cell.marks.at.as_ref().map_or(0.0, |a| a.len() as f64));
        let gap = js::max((cell.xs * sx * cell.ys * sy / count).sqrt(), diag / 200.0);
        let pscale = js::str_to_number(&js::to_exponential_exact(gap / DOT_PITCH, 5));
        let (ox, oy) = (loops[0].first().copied().unwrap_or(f64::NAN), loops[0].get(1).copied().unwrap_or(f64::NAN));
        return Some(CellHatch::Dots { pscale, ox, oy });
    }
    if marks == "picture" {
        return None;
    }
    let segs = cell.marks.segs.as_ref().filter(|s| !s.is_empty())?;
    if (t[0] * t[2] + t[1] * t[3]).abs() > 1e-3 * sx * sy {
        return None;
    }
    let flip = t[0] * t[3] - t[1] * t[2] < 0.0;
    let edges = grid_edges(segs, &cell.marks.bx, cell.xs, cell.ys, flip);
    if edges.is_empty() || edges.len() > MAX_EDGES {
        return None;
    }
    let (gx, gy) = (cell.xs * sx / GRID, cell.ys * sy / GRID);
    let fams = tile_lines(&Tile { u: [GRID, 0.0], v: [0.0, GRID], scale: gx, aspect: gy / gx, polys: Vec::new(), strokes: edges });
    if lines_over(&fams, diag) > MAX_DRAWN {
        return None;
    }
    let turn = t[1].atan2(t[0]);
    let (c, s) = (turn.cos(), turn.sin());
    let (bx, by) = (cell.marks.bx[0], cell.marks.bx[1]);
    let (ox, oy) = (t[0] * bx + t[2] * by + t[4], t[1] * bx + t[3] * by + t[5]);
    let patlines = fams
        .into_iter()
        .map(|f| Family {
            angle: f.angle + turn * 180.0 / std::f64::consts::PI,
            x: ox + f.x * c - f.y * s,
            y: oy + f.x * s + f.y * c,
            dx: f.dx,
            dy: f.dy,
            dashes: f.dashes,
        })
        .collect();
    Some(CellHatch::Custom { pattern: format!("PDF-CELL{}", js::num_to_string(n)), patlines })
}
