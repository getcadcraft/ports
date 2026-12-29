//! adapter.js (0.16 MW.1627, 0.17.0): the Printed hardware kind Adapter, DOM-free: a hollow piece from one outline to another, with a straight collar at
//! each end. Millimetres, 64-bit. The outlines, the matched rings of both skins, the thinnest-wall search that raises the wall factor, the mesh (positions
//! and indices) with its volume, the refusals and the reader of a file's adapter. The English text table `ADAPTER_EN` (UI words) is not ported here.

use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::f64::consts::PI;

const TAU: f64 = 2.0 * PI;
/// `ADAPTER_SHAPES`.
pub const ADAPTER_SHAPES: [&str; 4] = ["circle", "rect", "rounded", "polygon"];
/// `ADAPTER_SIZES`.
pub const ADAPTER_SIZES: [&str; 2] = ["inside", "outside"];
/// `ADAPTER_MAX_LEAN`: degrees from upright: steeper than this is refused.
pub const ADAPTER_MAX_LEAN: f64 = 70.0;
/// `ADAPTER_MAX_SIDES`.
pub const ADAPTER_MAX_SIDES: f64 = 64.0;
/// `ADAPTER_LENGTHS`.
pub const ADAPTER_LENGTHS: [&str; 12] =
    ["adADia", "adALen", "adAWid", "adARad", "adACol", "adBDia", "adBLen", "adBWid", "adBRad", "adBCol", "adOffX", "adOffY"];
/// `ADAPTER_FIELDS`.
pub const ADAPTER_FIELDS: [&str; 17] = [
    "adADia", "adALen", "adAWid", "adARad", "adASides", "adACol", "adBDia", "adBLen", "adBWid", "adBRad", "adBSides", "adBCol", "height",
    "wall", "adOffX", "adOffY", "adTurn",
];

/// `ADAPTER_DEFAULTS`.
pub fn adapter_defaults() -> Value {
    json!({"op": "new", "height": 50, "wall": 2, "adSizes": "inside",
        "adA": "circle", "adADia": 40, "adALen": 40, "adAWid": 40, "adARad": 5, "adASides": 6, "adACol": 10,
        "adB": "rect", "adBDia": 40, "adBLen": 60, "adBWid": 30, "adBRad": 5, "adBSides": 6, "adBCol": 10,
        "adOffX": 0, "adOffY": 0, "adTurn": 0})
}
fn f(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn n6(x: f64) -> Value {
    jv::num(r6(x))
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}
fn is_s(v: &Value, k: &str, s: &str) -> bool {
    jv::is_str(v.get(k), s)
}

/// `adapterShows(f, k)`: whether Properties lists an adapter number now.
pub fn adapter_shows(v: &Value, k: &str) -> bool {
    // /^ad([AB])(Dia|Len|Wid|Rad|Sides|Col)$/
    let Some(rest) = k.strip_prefix("ad") else { return true };
    let mut ch = rest.chars();
    let (Some(e), tail) = (ch.next(), ch.as_str()) else { return true };
    if e != 'A' && e != 'B' {
        return true;
    }
    if !["Dia", "Len", "Wid", "Rad", "Sides", "Col"].contains(&tail) {
        return true;
    }
    let shape = jv::as_str(v.get(format!("ad{e}"))).unwrap_or("");
    match tail {
        "Dia" => shape == "circle" || shape == "polygon",
        "Len" | "Wid" => shape == "rect" || shape == "rounded",
        "Rad" => shape == "rounded",
        "Sides" => shape == "polygon",
        _ => true,
    }
}

#[derive(Clone, Debug)]
struct End {
    shape: String,
    dia: f64,
    len: f64,
    wid: f64,
    rad: f64,
    sides: f64,
    col: f64,
}
fn end_of(v: &Value, e: char) -> End {
    End {
        shape: jv::as_str(v.get(format!("ad{e}"))).unwrap_or("").to_string(),
        dia: f(v, &format!("ad{e}Dia")),
        len: f(v, &format!("ad{e}Len")),
        wid: f(v, &format!("ad{e}Wid")),
        rad: f(v, &format!("ad{e}Rad")),
        sides: f(v, &format!("ad{e}Sides")),
        col: f(v, &format!("ad{e}Col")),
    }
}
type P2 = [f64; 2];
type P3 = [f64; 3];

/// `adapterOutline(end, res)`: the typed outline of an end as a convex polygon (counter-clockwise, centred on the origin).
fn outline(end: &End, res: usize) -> Vec<P2> {
    let r = res as f64;
    if end.shape == "circle" {
        return (0..res).map(|i| [end.dia / 2.0 * js::cos(TAU * i as f64 / r), end.dia / 2.0 * js::sin(TAU * i as f64 / r)]).collect();
    }
    if end.shape == "polygon" {
        let n = end.sides;
        let cnt = if n.is_finite() && n > 0.0 { n as usize } else { 0 };
        return (0..cnt)
            .map(|i| {
                let a = -PI / 2.0 + PI / n + TAU * i as f64 / n;
                [end.dia / 2.0 * js::cos(a), end.dia / 2.0 * js::sin(a)]
            })
            .collect();
    }
    let (x, y) = (end.len / 2.0, end.wid / 2.0);
    let rr = if end.shape == "rounded" { js::min(js::min(end.rad, x), y) } else { 0.0 };
    if !(rr > 0.0) {
        return vec![[x, -y], [x, y], [-x, y], [-x, -y]];
    }
    let n = js::max(3.0, js::round(r / 4.0)) as usize;
    let mut out: Vec<P2> = Vec::new();
    for (cx, cy, a0) in [(x - rr, -(y - rr), -PI / 2.0), (x - rr, y - rr, 0.0), (-(x - rr), y - rr, PI / 2.0), (-(x - rr), -(y - rr), PI)] {
        for i in 0..=n {
            let a = a0 + (PI / 2.0) * i as f64 / n as f64;
            let p = [cx + rr * js::cos(a), cy + rr * js::sin(a)];
            let far = out.last().is_none_or(|q| js::hypot2(p[0] - q[0], p[1] - q[1]) > 1e-9);
            if far {
                out.push(p);
            }
        }
    }
    if let (Some(a), Some(b)) = (out.first(), out.last()) {
        if js::hypot2(a[0] - b[0], a[1] - b[1]) <= 1e-9 {
            out.pop();
        }
    }
    out
}

/// `offsetConvex(poly, d)`: a convex polygon with every side moved by d (+ out, - in).
fn offset_convex(poly: &[P2], d: f64) -> Vec<P2> {
    let mut size = 0.0_f64;
    for p in poly {
        size = js::max(js::max(size, p[0].abs()), p[1].abs());
    }
    let b = 4.0 * (size + d.abs()) + 10.0;
    let mut out: Vec<P2> = vec![[-b, -b], [b, -b], [b, b], [-b, b]];
    let mut i = 0;
    while i < poly.len() && !out.is_empty() {
        let a = poly[i];
        let bb = poly[(i + 1) % poly.len()];
        i += 1;
        let l = js::hypot2(bb[0] - a[0], bb[1] - a[1]);
        if !(l > 1e-12) {
            continue;
        }
        let nx = (bb[1] - a[1]) / l;
        let ny = -(bb[0] - a[0]) / l;
        let c = nx * a[0] + ny * a[1] + d;
        let mut next: Vec<P2> = Vec::new();
        for j in 0..out.len() {
            let p = out[j];
            let q = out[(j + 1) % out.len()];
            let sp = nx * p[0] + ny * p[1] - c;
            let sq = nx * q[0] + ny * q[1] - c;
            if sp <= 1e-9 {
                next.push(p);
            }
            if (sp < -1e-9 && sq > 1e-9) || (sp > 1e-9 && sq < -1e-9) {
                let u = sp / (sp - sq);
                next.push([p[0] + u * (q[0] - p[0]), p[1] + u * (q[1] - p[1])]);
            }
        }
        let keep: Vec<P2> = (0..next.len())
            .filter(|&j| {
                let p = next[j];
                let q = next[(j + 1) % next.len()];
                next.len() < 2 || js::hypot2(p[0] - q[0], p[1] - q[1]) > 1e-8
            })
            .map(|j| next[j])
            .collect();
        out = keep;
    }
    out
}
fn turned(poly: Vec<P2>, deg: f64) -> Vec<P2> {
    if deg == 0.0 || deg.is_nan() {
        return poly;
    }
    let (c, s) = (js::cos(deg * PI / 180.0), js::sin(deg * PI / 180.0));
    poly.into_iter().map(|[x, y]| [x * c - y * s, x * s + y * c]).collect()
}
const START: f64 = -PI + 0.001234;
fn angle_of(p: &P2) -> f64 {
    let mut a = js::atan2(p[1], p[0]);
    if a < START {
        a += TAU;
    }
    a
}
/// Where the ray at angle a from the origin leaves a convex polygon that holds the origin.
fn ray_hit(poly: &[P2], a: f64) -> P2 {
    let (ux, uy) = (js::cos(a), js::sin(a));
    let mut best = f64::INFINITY;
    for i in 0..poly.len() {
        let p = poly[i];
        let q = poly[(i + 1) % poly.len()];
        let (nx, ny) = (q[1] - p[1], p[0] - q[0]);
        let den = nx * ux + ny * uy;
        if den > 1e-12 {
            let t = (nx * p[0] + ny * p[1]) / den;
            if t < best {
                best = t;
            }
        }
    }
    [best * ux, best * uy]
}
fn sub(a: &P3, b: &P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: &P3, b: &P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: &P3, b: &P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// The distance from p to the triangle abc (Ericson's closest point).
fn point_tri(p: &P3, a: &P3, b: &P3, c: &P3) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(&ab, &ap), dot(&ac, &ap));
    let at = |q: P3| js::hypot3(p[0] - q[0], p[1] - q[1], p[2] - q[2]);
    if d1 <= 0.0 && d2 <= 0.0 {
        return at(*a);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(&ab, &bp), dot(&ac, &bp));
    if d3 >= 0.0 && d4 <= d3 {
        return at(*b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return at([a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]]);
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(&ab, &cp), dot(&ac, &cp));
    if d6 >= 0.0 && d5 <= d6 {
        return at(*c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return at([a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return at([b[0] + w * (c[0] - b[0]), b[1] + w * (c[1] - b[1]), b[2] + w * (c[2] - b[2])]);
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    at([a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w])
}
/// Flat matching: both outlines have their corners in the same order and every side of one is parallel to the matching side of the other.
fn flat_pair(v: &Value) -> bool {
    let turn = f(v, "adTurn");
    let no_turn = turn == 0.0 || turn.is_nan();
    no_turn
        && ((is_s(v, "adA", "rect") && is_s(v, "adB", "rect"))
            || (is_s(v, "adA", "polygon") && is_s(v, "adB", "polygon") && f(v, "adASides") == f(v, "adBSides")))
}

const KEYS: [&str; 6] = ["A0", "B0", "Aw", "Bw", "Ak", "Bk"];
/// The rings and the two skins of a piece (the JS `skins` result, kept as the build's `shape`).
#[derive(Clone, Debug)]
pub struct Skins {
    pub n: usize,
    pub top: f64,
    /// Where the first collar ends, and where the slope starts and ends on the skin.
    pub z_a: f64,
    pub in_a: f64,
    pub in_b: f64,
    pub flat: bool,
    pub typed: Vec<Vec<P3>>,
    pub other: Vec<Vec<P3>>,
    pub inside: bool,
    ring_bad: bool,
}
/// `skins(f, res, k)`: the rings and the two skins for a wall factor k; `None` where the rings do not match up (the JS then reads past a ring).
fn skins(v: &Value, res: usize, k: f64) -> Option<Skins> {
    let (a, b) = (end_of(v, 'A'), end_of(v, 'B'));
    let (w, h) = (f(v, "wall"), f(v, "height"));
    let sign = if is_s(v, "adSizes", "inside") { 1.0 } else { -1.0 };
    let p_a = outline(&a, res);
    let p_b = turned(outline(&b, res), f(v, "adTurn"));
    let flat = flat_pair(v);
    let wk = w * k;
    let lean = wk - w > 1e-9 && h > 0.0;
    let shapes: [Vec<P2>; 6] = [
        p_a.clone(),
        p_b.clone(),
        offset_convex(&p_a, sign * w),
        offset_convex(&p_b, sign * w),
        offset_convex(&p_a, sign * wk),
        offset_convex(&p_b, sign * wk),
    ];
    let mut angles: Vec<f64> = Vec::new();
    if !flat {
        let mut all: Vec<f64> = shapes.iter().flat_map(|s| s.iter().map(angle_of)).collect();
        all.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        angles = all.iter().enumerate().filter(|(i, a)| *i == 0 || **a - all[*i - 1] > 1e-7).map(|(_, a)| *a).collect();
        if angles.len() > 1 && angles[0] + TAU - angles[angles.len() - 1] <= 1e-7 {
            angles.pop();
        }
    }
    let off_x = f(v, "adOffX");
    let off_y = f(v, "adOffY");
    let mut rings: Vec<Vec<P2>> = Vec::new();
    for (key, poly) in KEYS.iter().zip(shapes.iter()) {
        let pts: Vec<P2> = if flat {
            let mut c = poly.clone();
            c.sort_by(|p, q| angle_of(p).partial_cmp(&angle_of(q)).unwrap_or(std::cmp::Ordering::Equal));
            c
        } else {
            angles.iter().map(|a| ray_hit(poly, *a)).collect()
        };
        let off = key.starts_with('B');
        rings.push(pts.into_iter().map(|[x, y]| [x + if off { off_x } else { 0.0 }, y + if off { off_y } else { 0.0 }]).collect());
    }
    let ring = |key: &str| -> &Vec<P2> { &rings[KEYS.iter().position(|k| *k == key).unwrap_or(0)] };
    let (z_a, z_b) = (a.col, a.col + h);
    let top = z_b + b.col;
    let mut typed: Vec<(f64, &str)> = Vec::new();
    let mut other: Vec<(f64, &str)> = Vec::new();
    let (mut in_a, mut in_b) = (z_a, z_b);
    let mut mitre: Option<f64> = None;
    let no_off = !(off_x != 0.0 && !off_x.is_nan()) && !(off_y != 0.0 && !off_y.is_nan());
    let no_turn = f(v, "adTurn") == 0.0 || f(v, "adTurn").is_nan();
    if lean && is_s(v, "adA", "circle") && is_s(v, "adB", "circle") && no_off && no_turn {
        let m = (b.dia - a.dia) / 2.0 / h;
        let shift = sign * (wk - w) / js::cos(PI / res as f64) / m;
        let ok_a = !(a.col > 0.0) || (z_a - shift > 1e-6 && z_a - shift < z_b);
        let ok_b = !(b.col > 0.0) || (z_b - shift < top - 1e-6 && z_b - shift > z_a);
        if m.abs() > 1e-9 && ok_a && ok_b {
            mitre = Some(shift);
        }
    }
    if h > 0.0 {
        if a.col > 0.0 {
            typed.push((0.0, "A0"));
        }
        typed.push((z_a, "A0"));
        typed.push((z_b, "B0"));
        if b.col > 0.0 {
            typed.push((top, "B0"));
        }
    }
    if h > 0.0 && mitre.is_some() {
        let m = mitre.unwrap_or(0.0);
        if a.col > 0.0 {
            other.push((0.0, "Aw"));
            other.push((z_a - m, "Aw"));
        } else {
            other.push((z_a, "Ak"));
        }
        if b.col > 0.0 {
            other.push((z_b - m, "Bw"));
            other.push((top, "Bw"));
        } else {
            other.push((z_b, "Bk"));
        }
    } else if h > 0.0 {
        in_a = if lean { z_a - js::min(w, a.col) } else { z_a };
        in_b = if lean { z_b + js::min(w, b.col) } else { z_b };
        if in_a > 0.0 {
            other.push((0.0, "Aw"));
            if lean {
                other.push((in_a, "Aw"));
            }
        }
        if lean {
            other.push((in_a, "Ak"));
            if z_a - in_a > 1e-9 {
                other.push((z_a, "Ak"));
            }
        } else {
            other.push((z_a, "Aw"));
        }
        other.push((z_b, if lean { "Bk" } else { "Bw" }));
        if lean && in_b - z_b > 1e-9 {
            other.push((in_b, "Bk"));
        }
        if top - in_b > 1e-9 {
            if lean {
                other.push((in_b, "Bw"));
            }
            other.push((top, "Bw"));
        }
    } else {
        typed.push((0.0, "A0"));
        typed.push((top, "A0"));
        other.push((0.0, "Aw"));
        other.push((top, "Aw"));
    }
    let n = ring("A0").len();
    let ring_bad = rings.iter().any(|r| r.len() < 3 || r.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()));
    if rings.iter().any(|r| r.len() != n) {
        return None;
    }
    let level = |(z, key): &(f64, &str)| -> Vec<P3> { ring(key).iter().map(|[x, y]| [*x, *y, *z]).collect() };
    Some(Skins {
        n,
        top,
        z_a,
        in_a,
        in_b,
        flat,
        typed: typed.iter().map(level).collect(),
        other: other.iter().map(level).collect(),
        inside: sign > 0.0,
        ring_bad,
    })
}

/// The triangles of a skin, band by band: `(ray index, triangle)`.
fn band_tris(levels: &[Vec<P3>], n: usize) -> Vec<(usize, [P3; 3])> {
    let mut out = Vec::new();
    for b in 0..levels.len().saturating_sub(1) {
        for i in 0..n {
            let j = (i + 1) % n;
            let (p, q) = (&levels[b], &levels[b + 1]);
            out.push((i, [p[i], p[j], q[j]]));
            out.push((i, [p[i], q[j], q[i]]));
        }
    }
    out
}
type Boxed = ([P3; 3], [f64; 6]);
/// The thinnest wall between the two skins: points of each (corners, side middles, centres) against the other's triangles near the same ray.
fn thinnest(s: &Skins) -> f64 {
    let n = s.n;
    let win = js::max(8.0, (n as f64 / 10.0).ceil()) as i64;
    let one = band_tris(&s.typed, n);
    let two = band_tris(&s.other, n);
    let mut least = f64::INFINITY;
    let mut scan = |from: &[(usize, [P3; 3])], to: &[(usize, [P3; 3])]| {
        let mut by_ray: Vec<Vec<Boxed>> = vec![Vec::new(); n];
        for (i, tri) in to {
            let mut bx = [0.0; 6];
            for c in 0..3 {
                bx[2 * c] = js::min(js::min(tri[0][c], tri[1][c]), tri[2][c]);
                bx[2 * c + 1] = js::max(js::max(tri[0][c], tri[1][c]), tri[2][c]);
            }
            if let Some(slot) = by_ray.get_mut(*i) {
                slot.push((*tri, bx));
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        let span = if 2 * win + 1 >= n as i64 { n as i64 } else { 2 * win + 1 };
        for (i, tri) in from {
            let [a, b, c] = tri;
            let mid = |p: &P3, q: &P3| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
            let pts = [
                *a,
                *b,
                *c,
                mid(a, b),
                mid(b, c),
                mid(c, a),
                [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0],
            ];
            for p in pts {
                let key = format!("{},{},{}", js::to_fixed(p[0], 5), js::to_fixed(p[1], 5), js::to_fixed(p[2], 5));
                if !seen.insert(key) {
                    continue;
                }
                for sidx in 0..span {
                    let r = (((*i as i64 - win + sidx) % n as i64) + n as i64) % n as i64;
                    let Some(list) = by_ray.get(r as usize) else { continue };
                    for (v, bx) in list {
                        if p[2] < bx[4] - least
                            || p[2] > bx[5] + least
                            || p[0] < bx[0] - least
                            || p[0] > bx[1] + least
                            || p[1] < bx[2] - least
                            || p[1] > bx[3] + least
                        {
                            continue;
                        }
                        let d = point_tri(&p, &v[0], &v[1], &v[2]);
                        if d < least {
                            least = d;
                        }
                    }
                }
            }
        }
    };
    scan(&one, &two);
    scan(&two, &one);
    least
}
/// The steepest lean from upright of the typed skin's transition (radians).
fn lean_of(s: &Skins) -> f64 {
    let mut most = 0.0_f64;
    for (_, tri) in band_tris(&s.typed, s.n) {
        let nv = cross(&sub(&tri[1], &tri[0]), &sub(&tri[2], &tri[0]));
        let l = js::hypot3(nv[0], nv[1], nv[2]);
        if l > 1e-12 {
            most = js::max(most, js::min(1.0, nv[2].abs() / l).asin());
        }
    }
    most
}
fn p(k: &'static str, vars: Value) -> Option<(&'static str, Value)> {
    Some((k, vars))
}
/// What is wrong with the typed values alone.
fn typed_problem(v: &Value) -> Option<(&'static str, Value)> {
    let shape_ok = |k: &str| jv::as_str(v.get(k)).is_some_and(|s| ADAPTER_SHAPES.contains(&s));
    if !shape_ok("adA") || !shape_ok("adB") || !jv::as_str(v.get("adSizes")).is_some_and(|s| ADAPTER_SIZES.contains(&s)) {
        return p("hardware.err.kind", Value::Null);
    }
    let wall = f(v, "wall");
    if !pos(wall) || !nn(f(v, "height")) {
        return p("hardware.err.positive", Value::Null);
    }
    if ![f(v, "adOffX"), f(v, "adOffY"), f(v, "adTurn")].iter().all(|x| x.is_finite()) {
        return p("hardware.err.positive", Value::Null);
    }
    let mut smallest = f64::INFINITY;
    for e in ['A', 'B'] {
        let end = end_of(v, e);
        if !nn(end.col) {
            return p("hardware.err.positive", Value::Null);
        }
        if end.shape == "polygon" {
            if !(js::is_integer(end.sides) && end.sides >= 3.0 && end.sides <= ADAPTER_MAX_SIDES) {
                return p("hardware.err.adapter_sides", json!({"end": e.to_string(), "min": 3, "max": ADAPTER_MAX_SIDES}));
            }
            if !pos(end.dia) {
                return p("hardware.err.positive", Value::Null);
            }
            smallest = js::min(smallest, end.dia * js::cos(PI / end.sides));
        } else if end.shape == "circle" {
            if !pos(end.dia) {
                return p("hardware.err.positive", Value::Null);
            }
            smallest = js::min(smallest, end.dia);
        } else {
            if !pos(end.len) || !pos(end.wid) {
                return p("hardware.err.positive", Value::Null);
            }
            if end.shape == "rounded" && !(nn(end.rad) && end.rad <= js::min(end.len, end.wid) / 2.0 + 1e-9) {
                return p("hardware.err.adapter_radius", json!({"end": e.to_string(), "max": n6(js::min(end.len, end.wid) / 2.0)}));
            }
            smallest = js::min(js::min(smallest, end.len), end.wid);
        }
    }
    if wall > smallest / 2.0 + 1e-9 {
        return p("hardware.err.adapter_wall", json!({"wall": n6(wall), "size": n6(smallest), "max": n6(smallest / 2.0)}));
    }
    if f(v, "height") == 0.0 {
        let a = outline(&end_of(v, 'A'), 64);
        let b = turned(outline(&end_of(v, 'B'), 64), f(v, "adTurn"));
        let (ox, oy) = (f(v, "adOffX"), f(v, "adOffY"));
        let same =
            ox == 0.0 && oy == 0.0 && a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| js::hypot2(p[0] - q[0], p[1] - q[1]) < 1e-6));
        if !same {
            return p("hardware.err.adapter_flat", Value::Null);
        }
        if !(f(v, "adACol") + f(v, "adBCol") > 0.0) {
            return p("hardware.err.adapter_nothing", Value::Null);
        }
    }
    None
}

/// The whole piece: a refusal, or its mesh and facts (`adapterBuild`).
#[derive(Clone, Debug)]
pub struct AdapterBuild {
    pub problem: Option<(&'static str, Value)>,
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub facts: Value,
    /// The levels and sizes `adapterSurfs` reads (`shape`); none for a refusal.
    pub shape: Option<Skins>,
}
fn refused(k: &'static str, vars: Value) -> AdapterBuild {
    AdapterBuild { problem: Some((k, vars)), positions: Vec::new(), indices: Vec::new(), facts: Value::Null, shape: None }
}
/// `adapterBuild(f, res)`.
pub fn adapter_build(v: &Value, res: f64) -> AdapterBuild {
    let res = js::max(8.0, js::min(360.0, js::round(res))) as usize;
    if let Some((k, vars)) = typed_problem(v) {
        return refused(k, vars);
    }
    let thick = || refused("hardware.err.adapter_thick", Value::Null);
    let Some(mut s) = skins(v, res, 1.0) else { return thick() };
    let lean = lean_of(&s);
    let lean_deg = lean * 180.0 / PI;
    if lean_deg > ADAPTER_MAX_LEAN {
        return refused("hardware.err.adapter_lean", json!({"deg": js::round(lean_deg), "max": ADAPTER_MAX_LEAN}));
    }
    let mut k = 1.0 / js::cos(lean);
    let mut thin = 0.0;
    let w = f(v, "wall");
    for _pass in 0..6 {
        let Some(next) = skins(v, res, k) else { return thick() };
        s = next;
        if s.ring_bad {
            return thick();
        }
        thin = thinnest(&s);
        if thin >= w - 1e-7 * js::max(1.0, w) {
            break;
        }
        k *= js::min(1.5, w / js::max(thin, w / 4.0)) * 1.0005;
        if k > 4.0 {
            break;
        }
    }
    if !(thin >= w - 1e-6 * js::max(1.0, w)) {
        let t3 = js::to_fixed(thin, 3).parse::<f64>().unwrap_or(f64::NAN);
        return refused("hardware.err.adapter_thin", json!({"thin": n6(t3), "wall": n6(w)}));
    }
    let n = s.n;
    let (outer, inner) = if s.inside { (&s.other, &s.typed) } else { (&s.typed, &s.other) };
    let mut positions: Vec<f64> = Vec::new();
    let mut indices: Vec<usize> = Vec::new();
    let mut put = |levels: &Vec<Vec<P3>>| -> Vec<Vec<usize>> {
        levels
            .iter()
            .map(|ring| {
                ring.iter()
                    .map(|q| {
                        positions.extend_from_slice(q);
                        positions.len() / 3 - 1
                    })
                    .collect()
            })
            .collect()
    };
    let o = put(outer);
    let ii = put(inner);
    for i in 0..n {
        let j = (i + 1) % n;
        let mut quad = |a: usize, b: usize, c: usize, d: usize| indices.extend_from_slice(&[a, b, c, a, c, d]);
        for b in 0..o.len().saturating_sub(1) {
            quad(o[b][i], o[b][j], o[b + 1][j], o[b + 1][i]);
        }
        for b in 0..ii.len().saturating_sub(1) {
            indices.extend_from_slice(&[ii[b][i], ii[b + 1][j], ii[b][j], ii[b][i], ii[b + 1][i], ii[b + 1][j]]);
        }
        let mut quad = |a: usize, b: usize, c: usize, d: usize| indices.extend_from_slice(&[a, b, c, a, c, d]);
        quad(o[0][i], ii[0][i], ii[0][j], o[0][j]);
        let (t, u) = (o.len() - 1, ii.len() - 1);
        quad(o[t][i], o[t][j], ii[u][j], ii[u][i]);
    }
    let at = |i: usize| -> P3 { [positions[3 * i], positions[3 * i + 1], positions[3 * i + 2]] };
    let mut volume = 0.0;
    for t in indices.chunks(3) {
        if let [a, b, c] = t {
            volume += dot(&at(*a), &cross(&at(*b), &at(*c))) / 6.0;
        }
    }
    if !(volume > 0.0) {
        return thick();
    }
    let k_used = if f(v, "height") > 0.0 { k } else { 1.0 };
    let inside = |e: char| -> Value {
        let end = end_of(v, e);
        let d = if is_s(v, "adSizes", "inside") {
            0.0
        } else if end.col > 0.0 {
            w
        } else {
            w * k_used
        };
        if end.shape == "circle" {
            json!({"shape": "circle", "dia": jv::num(end.dia - 2.0 * d / js::cos(PI / res as f64))})
        } else if end.shape == "polygon" {
            json!({"shape": "polygon", "sides": jv::num(end.sides), "dia": jv::num(end.dia - 2.0 * d / js::cos(PI / end.sides))})
        } else {
            json!({"shape": end.shape, "len": jv::num(end.len - 2.0 * d), "wid": jv::num(end.wid - 2.0 * d),
                "rad": jv::num(if end.shape == "rounded" { js::max(0.0, end.rad - d) } else { 0.0 })})
        }
    };
    let facts = jv::obj(vec![
        ("volume", jv::num(volume)),
        ("thinnest", jv::num(thin)),
        ("lean", jv::num(lean_deg)),
        ("a", inside('A')),
        ("b", inside('B')),
        ("top", jv::num(s.top)),
    ]);
    AdapterBuild { problem: None, positions, indices, facts, shape: Some(s) }
}
/// `adapterProblem(f)`: the message key and its values when the adapter cannot be made, else none.
pub fn adapter_problem(v: &Value) -> Option<(&'static str, Value)> {
    adapter_build(v, 64.0).problem
}

/// `readAdapter(f, out, need, num)`: read a file's adapter into `out` (untrusted input). `num(v)` = a finite size in range; `None` where the JS's
/// `need(ok)` throws.
pub fn read_adapter(v: &Value, out: &mut Value, num: &dyn Fn(Option<&Value>) -> bool) -> Option<()> {
    let need = |ok: bool| ok.then_some(());
    let plain = |x: Option<&Value>| matches!(x, Some(Value::Number(_)));
    for k in ADAPTER_LENGTHS {
        if k == "adOffX" || k == "adOffY" {
            need(v.get(k).is_none() || (plain(v.get(k)) && jv::n(v, k).abs() <= 1e6))?;
        } else {
            need(v.get(k).is_none() || num(v.get(k)))?;
        }
    }
    need(v.get("adTurn").is_none() || (plain(v.get("adTurn")) && jv::n(v, "adTurn").abs() <= 3600.0))?;
    for k in ["adASides", "adBSides"] {
        need(v.get(k).is_none() || jv::int(v.get(k)).is_some_and(|x| (0.0..=1000.0).contains(&x)))?;
    }
    for k in ["adA", "adB"] {
        need(v.get(k).is_none() || jv::as_str(v.get(k)).is_some_and(|s| ADAPTER_SHAPES.contains(&s)))?;
    }
    need(v.get("adSizes").is_none() || jv::as_str(v.get("adSizes")).is_some_and(|s| ADAPTER_SIZES.contains(&s)))?;
    let d = adapter_defaults();
    if let Some(m) = d.as_object() {
        for (k, dv) in m {
            if k != "op" {
                jv::set(out, k, v.get(k).cloned().unwrap_or_else(|| dv.clone()));
            }
        }
    }
    Some(())
}
/// `usesAdapter(part)`: an older PartCraft does not know the kind.
pub fn uses_adapter(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|x| jv::is_str(x.get("type"), "hardware") && jv::is_str(x.get("kind"), "adapter"))
}
