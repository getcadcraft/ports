//! beam-blockouts.js (BimCraft 0.17.0): box openings through a straight, level beam (a blockout): where a column or a pipe passes.
//! Pure: no IFC, no DOM. Millimetres. The beam's own frame: x from its start along it, y across (+ = left of start → end), z up from the
//! beam's top (so the section lies at z ≤ 0). The section's loops are centred on the middle of the section: the outline first, its holes after.

use crate::api::R;
use crate::draw::writer::key_err;
use crate::js::round;
use crate::jsv;
use serde_json::Value as J;

pub const BLOCKOUT_MAX: usize = 24;
/// `BLOCKOUT_DEFAULTS`: length, width, depth, across, down
pub const BLOCKOUT_DEFAULTS: [(&str, f64); 5] = [("length", 400.0), ("width", 400.0), ("depth", 0.0), ("across", 0.0), ("down", 0.0)];
const OVER: f64 = 2.0;
const NEAR: f64 = 0.5;
const TINY: f64 = 1.0;
type Pt = [f64; 2];

/// One blockout: `along` (start of the beam → the middle of the hole), `length` (along), `width` (across), `depth` (0 = through the
/// whole section), `across` (the middle of the hole from the beam's center line), `down` (how far under the top the hole starts).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blockout {
    pub along: f64,
    pub length: f64,
    pub width: f64,
    pub depth: f64,
    pub across: f64,
    pub down: f64,
}
/// `beam` = { len, bulge, endRise }
#[derive(Clone, Copy, Debug, Default)]
pub struct BeamFrame {
    pub len: f64,
    pub bulge: f64,
    pub end_rise: f64,
}
/// `sec` = { width, depth, loops }
#[derive(Clone, Debug, Default)]
pub struct Sec {
    pub width: f64,
    pub depth: f64,
    pub loops: Vec<Vec<Pt>>,
}
/// A box of the beam's frame: x, y, z ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxR {
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub z: [f64; 2],
}
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
fn n(v: Option<&J>) -> f64 {
    let x = jsv::num(v);
    if x.is_finite() { x } else { 0.0 }
}
/// `tidy(b)` of a raw record
pub fn tidy_json(b: &J) -> Blockout {
    Blockout {
        along: n(b.get("along")),
        length: n(b.get("length")),
        width: n(b.get("width")),
        depth: crate::js::max(0.0, n(b.get("depth"))),
        across: n(b.get("across")),
        down: crate::js::max(0.0, n(b.get("down"))),
    }
}
fn tidy(b: &Blockout) -> Blockout {
    Blockout { depth: crate::js::max(0.0, b.depth), down: crate::js::max(0.0, b.down), ..*b }
}
/// One side of a polygon kept: axis 0 | 1, sign +1 keeps ≥ at, −1 keeps ≤ at.
fn half(poly: &[Pt], axis: usize, sign: f64, at: f64) -> Vec<Pt> {
    let m = poly.len();
    let mut out = Vec::new();
    for i in 0..m {
        let (p, q) = (poly[i], poly[(i + 1) % m]);
        let (dp, dq) = (sign * (p[axis] - at), sign * (q[axis] - at));
        if dp >= 0.0 {
            out.push(p);
        }
        if (dp >= 0.0) != (dq >= 0.0) {
            let t = dp / (dp - dq);
            out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    out
}
/// `areaIn(poly, u0, u1, v0, v1)`
pub fn area_in(poly: &[Pt], u0: f64, u1: f64, v0: f64, v1: f64) -> f64 {
    let c = half(&half(&half(&half(poly, 0, 1.0, u0), 0, -1.0, u1), 1, 1.0, v0), 1, -1.0, v1);
    let mut s = 0.0;
    for i in 0..c.len() {
        let (p, q) = (c[i], c[(i + 1) % c.len()]);
        s += p[0] * q[1] - q[0] * p[1];
    }
    s.abs() / 2.0
}
/// `solidIn(loops, u0, u1, v0, v1)`: the section's material inside a rectangle of the cross-section
pub fn solid_in(loops: &[Vec<Pt>], u0: f64, u1: f64, v0: f64, v1: f64) -> f64 {
    loops.iter().enumerate().fold(0.0, |s, (i, l)| s + (if i != 0 { -1.0 } else { 1.0 }) * area_in(l, u0, u1, v0, v1))
}
/// `crossOf(b, sec)`: the hole in the cross-section, not yet pushed past the edges: (y, z) with z from the top
pub fn cross_of(b: &Blockout, sec: &Sec) -> ([f64; 2], [f64; 2]) {
    let through = !(b.depth > 0.0);
    let y = [b.across - b.width / 2.0, b.across + b.width / 2.0];
    let z = if through { [-sec.depth, 0.0] } else { [-b.down - b.depth, -b.down] };
    (y, z)
}
/// `overlapsEnds(b, len)`
pub fn overlaps_ends(b: &Blockout, len: f64) -> bool {
    b.along - b.length / 2.0 < len - NEAR && b.along + b.length / 2.0 > NEAR
}
/// `cutsSection(b, sec)`
pub fn cuts_section(b: &Blockout, sec: &Sec) -> bool {
    let (y, z) = cross_of(b, sec);
    let h = sec.depth / 2.0;
    solid_in(&sec.loops, y[0], y[1], z[0] + h, z[1] + h) > TINY
}
/// `cleanBlockouts(list, beam, sec, check)`: the list with numbers only; the error key when a new entry (index in `check`, default all) is too
/// small, beyond the beam's ends or outside the section, when the beam is curved or sloped, or there are too many.
pub fn clean_blockouts(list: Option<&J>, beam: &BeamFrame, sec: &Sec, check: Option<&[usize]>) -> R<Vec<Blockout>> {
    let out: Vec<Blockout> = match list {
        Some(J::Array(a)) => a.iter().map(tidy_json).collect(),
        _ => Vec::new(),
    };
    if out.is_empty() {
        return Ok(out);
    }
    if truthy(beam.bulge) {
        return Err(key_err("struct.err.beam.blockout.curved"));
    }
    if truthy(beam.end_rise) {
        return Err(key_err("struct.err.beam.blockout.sloped"));
    }
    if out.len() > BLOCKOUT_MAX {
        return Err(key_err("struct.err.beam.blockout.many"));
    }
    for (i, b) in out.iter().enumerate() {
        if check.is_some_and(|c| !c.contains(&i)) {
            continue;
        }
        if !(b.length >= 10.0 && b.width >= 10.0 && (b.depth == 0.0 || b.depth >= 10.0)) {
            return Err(key_err("struct.err.beam.blockout.size"));
        }
        if !overlaps_ends(b, beam.len) {
            return Err(key_err("struct.err.beam.blockout.ends"));
        }
        if !cuts_section(b, sec) {
            return Err(key_err("struct.err.beam.blockout.outside"));
        }
    }
    Ok(out)
}
/// `blockoutBoxes(beam, list, sec)`: None = this one cuts nothing (the beam was shortened or narrowed past it); faces that reach the
/// section's edge or the beam's end are pushed 2 mm past it
pub fn blockout_boxes(beam: &BeamFrame, list: &[Blockout], sec: &Sec) -> Vec<Option<BoxR>> {
    if truthy(beam.bulge) || truthy(beam.end_rise) {
        return list.iter().map(|_| None).collect();
    }
    let (l, w, d) = (beam.len, sec.width / 2.0, sec.depth);
    list.iter()
        .map(tidy)
        .map(|b| {
            if !(b.length >= 10.0 && b.width >= 10.0) || !overlaps_ends(&b, l) || !cuts_section(&b, sec) {
                return None;
            }
            let (cy, cz) = cross_of(&b, sec);
            let mut x = [b.along - b.length / 2.0, b.along + b.length / 2.0];
            if x[0] <= NEAR {
                x[0] = crate::js::min(x[0], -OVER);
            }
            if x[1] >= l - NEAR {
                x[1] = crate::js::max(x[1], l + OVER);
            }
            let y = [
                if cy[0] <= -w + NEAR { crate::js::min(cy[0], -w - OVER) } else { cy[0] },
                if cy[1] >= w - NEAR { crate::js::max(cy[1], w + OVER) } else { cy[1] },
            ];
            let z = [
                if cz[0] <= -d + NEAR { crate::js::min(cz[0], -d - OVER) } else { cz[0] },
                if cz[1] >= -NEAR { crate::js::max(cz[1], OVER) } else { cz[1] },
            ];
            Some(BoxR { x, y, z })
        })
        .collect()
}
fn uniq(mut a: Vec<f64>) -> Vec<f64> {
    a.sort_by(|p, q| crate::js::num_cmp(*p, *q));
    a.dedup_by(|p, q| p == q || (p.is_nan() && q.is_nan()));
    a
}
/// `removedVolume(beam, list, sec, pieces)`: mm³ taken out of the beam's stretches `pieces` ([[from, length]]; None = the whole beam); overlaps count once
pub fn removed_volume(beam: &BeamFrame, list: &[Blockout], sec: &Sec, pieces: Option<&[[f64; 2]]>) -> f64 {
    let boxes: Vec<BoxR> = blockout_boxes(beam, list, sec).into_iter().flatten().collect();
    let h = sec.depth / 2.0;
    let whole = [[0.0, beam.len]];
    let pieces = pieces.unwrap_or(&whole);
    let mut v = 0.0;
    for &[from, l] in pieces {
        let mut xs: Vec<f64> = vec![from, from + l];
        xs.extend(boxes.iter().flat_map(|b| b.x));
        let xs: Vec<f64> = uniq(xs).into_iter().filter(|x| *x >= from && *x <= from + l).collect();
        for i in 0..xs.len().saturating_sub(1) {
            let mid = (xs[i] + xs[i + 1]) / 2.0;
            let on: Vec<&BoxR> = boxes.iter().filter(|b| b.x[0] < mid && b.x[1] > mid).collect();
            if on.is_empty() {
                continue;
            }
            let ys = uniq(on.iter().flat_map(|b| b.y).collect());
            let zs = uniq(on.iter().flat_map(|b| b.z).collect());
            let mut area = 0.0;
            for j in 0..ys.len().saturating_sub(1) {
                for k in 0..zs.len().saturating_sub(1) {
                    let (y, z) = ((ys[j] + ys[j + 1]) / 2.0, (zs[k] + zs[k + 1]) / 2.0);
                    if on.iter().any(|b| b.y[0] < y && b.y[1] > y && b.z[0] < z && b.z[1] > z) {
                        area += solid_in(&sec.loops, ys[j], ys[j + 1], zs[k] + h, zs[k + 1] + h);
                    }
                }
            }
            v += area * (xs[i + 1] - xs[i]);
        }
    }
    v
}
/// `mirrorBlockouts(list)`: `across` the other way (−0 is 0)
pub fn mirror_blockouts(list: &[Blockout]) -> Vec<Blockout> {
    list.iter()
        .map(|b| {
            let a = -b.across;
            Blockout { across: if a == 0.0 || a.is_nan() { 0.0 } else { a }, ..*b }
        })
        .collect()
}
/// `blockoutsText(list, u)`: "along,length,width,depth,across,down;…" in the file's length unit (u: mm → file units)
pub fn blockouts_text(list: &[Blockout], u: &dyn Fn(f64) -> f64) -> String {
    list.iter()
        .map(|b| {
            [b.along, b.length, b.width, b.depth, b.across, b.down]
                .iter()
                .map(|v| crate::js::num_str(u(if truthy(*v) { *v } else { 0.0 })))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join(";")
}
/// `blockoutsFromText(text, k)`: the list the file keeps, `k` file units → mm
pub fn blockouts_from_text(text: &str, k: f64) -> Vec<Blockout> {
    let mut out = Vec::new();
    for part in text.split(';') {
        let p: Vec<f64> = part.split(',').map(crate::js::str_num).collect();
        if p.len() != 6 || !p.iter().all(|v| v.is_finite()) {
            continue;
        }
        if out.len() >= BLOCKOUT_MAX {
            break;
        }
        let r = |v: f64| round(v * k * 1000.0) / 1000.0;
        out.push(Blockout { along: r(p[0]), length: r(p[1]), width: r(p[2]), depth: r(p[3]), across: r(p[4]), down: r(p[5]) });
    }
    out
}
/// A column as `columnClear` takes it (beam-cuts.js).
#[derive(Clone, Debug)]
pub struct ColumnBox {
    pub round: bool,
    pub at: Pt,
    pub width: f64,
    pub depth: f64,
    pub angle: f64,
}
/// `columnClear(a, b, c, list, depth)`: does this column pass wholly inside a blockout that goes through the beam's whole depth? Then the beam is not cut back at it.
pub fn column_clear(a: Pt, b: Pt, c: &ColumnBox, list: &[Blockout], depth: f64) -> bool {
    let l = cc_io_ifc::jsmath::hypot2(b[0] - a[0], b[1] - a[1]);
    if !(l > 0.0) || list.is_empty() {
        return false;
    }
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let frame = |p: Pt| -> Pt { [(p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1], -(p[0] - a[0]) * u[1] + (p[1] - a[1]) * u[0]] };
    let (lo, hi): (Pt, Pt);
    if c.round {
        let (m, r) = (frame(c.at), c.width / 2.0);
        lo = [m[0] - r, m[1] - r];
        hi = [m[0] + r, m[1] + r];
    } else {
        let t = c.angle * std::f64::consts::PI / 180.0;
        let (co, si) = (t.cos(), t.sin());
        let pts: Vec<Pt> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
            .iter()
            .map(|[i, j]| {
                let (x, y) = (i * c.width / 2.0, j * c.depth / 2.0);
                frame([c.at[0] + x * co - y * si, c.at[1] + x * si + y * co])
            })
            .collect();
        let mn = |k: usize| pts.iter().fold(f64::INFINITY, |m, p| crate::js::min(m, p[k]));
        let mx = |k: usize| pts.iter().fold(f64::NEG_INFINITY, |m, p| crate::js::max(m, p[k]));
        lo = [mn(0), mn(1)];
        hi = [mx(0), mx(1)];
    }
    list.iter().any(|o| {
        (!(o.depth > 0.0) || (!(o.down > 0.0) && o.depth >= depth - NEAR))
            && lo[0] >= o.along - o.length / 2.0 - NEAR
            && hi[0] <= o.along + o.length / 2.0 + NEAR
            && lo[1] >= o.across - o.width / 2.0 - NEAR
            && hi[1] <= o.across + o.width / 2.0 + NEAR
    })
}
