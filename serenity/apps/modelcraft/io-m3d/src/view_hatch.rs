//! io/view-hatch.js (0.16): a section hatch as line segments on the cut plane, so a line drawing keeps it as vectors. The
//! kinds and the spacing are those of section-hatch.js; the points are placed from the model's origin, so the pattern does
//! not move with the view. 64-bit.
//!
//! The few helpers of `section-hatch.js` and `section-hatch-custom.js` this stands on (`SPACING_M`, `isCustomKind`,
//! `familyGeom`, `dashRuns`, `planeAxes`, `trianglesArea`, `dominantMaterial`, `HATCH_PAPER`) are here with their JavaScript
//! names; those two files are not in any slice of this port.

use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use cc_m3d::vec::P3;

/// A very large cut takes a wider pattern instead of an endless file: most lines per loop set.
const MAX_LINES: f64 = 4000.0;
/// An iteration cap where the JavaScript would not end (an unbounded or zero scale).
const GUARD: usize = 1 << 24;

/// `SPACING_M`: the hatch spacing in metres at scale 1.
pub const SPACING_M: f64 = 0.05;
/// `HATCH_PAPER`.
pub const HATCH_PAPER: &str = "#eeeae0";
/// `HATCH_INK`.
pub const HATCH_INK: &str = "#2f3842";
/// `HALF_WIDTH`, `HALF_WIDTH_M`.
pub const HALF_WIDTH: f64 = 0.09;
pub const HALF_WIDTH_M: f64 = 0.0045;

/// One family of parallel lines of an add-on's pattern: angle (degrees), spacing and offset (mm at scale 1), dash [on, off] (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Family {
    pub angle: f64,
    pub spacing: f64,
    pub offset: f64,
    pub dash: Option<[f64; 2]>,
}

/// `isCustomKind(k)`: `/^addon:[a-z][a-z0-9.-]{1,63}\/[a-z][a-z0-9-]{0,40}$/`.
pub fn is_custom_kind(k: &str) -> bool {
    let Some(rest) = k.strip_prefix("addon:") else { return false };
    let Some((a, p)) = rest.split_once('/') else { return false };
    let first_lower = |s: &str| s.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    let ok_a = first_lower(a)
        && (2..=64).contains(&a.chars().count())
        && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-');
    let ok_p = first_lower(p)
        && (1..=41).contains(&p.chars().count())
        && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    ok_a && ok_p
}

/// The result of `familyGeom`: unit direction and normal of a family, spacing, offset, dash in metres at `scale`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geom {
    pub dx: f64,
    pub dy: f64,
    pub nx: f64,
    pub ny: f64,
    pub sp: f64,
    pub off: f64,
    pub on: f64,
    pub offd: f64,
}

/// `familyGeom(f, scale)`.
pub fn family_geom(f: &Family, scale: f64) -> Geom {
    let a = f.angle * std::f64::consts::PI / 180.0;
    let (c, s) = (a.jcos(), a.jsin());
    let k = scale / 1000.0;
    let (on, offd) = match f.dash {
        Some(d) => (d[0] * k, d[1] * k),
        None => (0.0, 0.0),
    };
    Geom { dx: c, dy: s, nx: -s, ny: c, sp: f.spacing * k, off: f.offset * k, on, offd }
}

/// `halfWidth(sp, scale)`: half width of a line in spacings.
pub fn half_width(sp: f64, scale: f64) -> f64 {
    js::min(HALF_WIDTH, HALF_WIDTH_M * scale / sp)
}

/// `dashRuns(ta, tb, on, off)`: the pieces of a dashed line: the stretches of the t range [ta, tb] that are "on", the dash
/// counted from t = 0.
pub fn dash_runs(ta: f64, tb: f64, on: f64, off: f64) -> Vec<[f64; 2]> {
    let p = on + off;
    let mut out = Vec::new();
    let mut k = (ta / p).floor();
    let mut n = 0usize;
    while k * p < tb && n < GUARD {
        let a = js::max(ta, k * p);
        let b = js::min(tb, k * p + on);
        if b - a > 1e-12 {
            out.push([a, b]);
        }
        k += 1.0;
        n += 1;
    }
    out
}

/// `trianglesArea(pos)`: the triangle area of a flat position array (x y z per corner, nine numbers a triangle).
pub fn triangles_area(pos: &[f64]) -> f64 {
    let mut a = 0.0;
    for t in 0..pos.len() / 9 {
        let g = |k: usize| pos[t * 9 + k];
        let (ux, uy, uz) = (g(3) - g(0), g(4) - g(1), g(5) - g(2));
        let (vx, vy, vz) = (g(6) - g(0), g(7) - g(1), g(8) - g(2));
        a += 0.5 * js::hypot3(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
    }
    a
}

/// `planeAxes(n)`: the axes of the pattern in a cut plane with unit normal n: level along the plane, and up it.
pub fn plane_axes(n: P3) -> (P3, P3) {
    let up = if n[2].abs() > 0.99 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let ex0 = [up[1] * n[2] - up[2] * n[1], up[2] * n[0] - up[0] * n[2], up[0] * n[1] - up[1] * n[0]];
    let l = js::or(js::hypot(&ex0), 1.0);
    let ex = [ex0[0] / l, ex0[1] / l, ex0[2] / l];
    let ey = [n[1] * ex[2] - n[2] * ex[1], n[2] * ex[0] - n[0] * ex[2], n[0] * ex[1] - n[1] * ex[0]];
    (ex, ey)
}

/// `dominantMaterial(groups)`: the material of a solid: the one that covers most of its face area (`mat:<id>`), else none.
/// `groups` = (id or none, area).
pub fn dominant_material(groups: &[(Option<String>, f64)]) -> Option<String> {
    let mut best: Option<&Option<String>> = None;
    let mut area = 0.0;
    for (id, a) in groups {
        if *a > area + 1e-12 {
            best = Some(id);
            area = *a;
        }
    }
    best.and_then(|b| b.clone()).filter(|s| is_material_key(s))
}

/// `KEY = /^mat:[a-z0-9][a-z0-9-]{0,39}$/`.
fn is_material_key(s: &str) -> bool {
    let Some(r) = s.strip_prefix("mat:") else { return false };
    let mut it = r.chars();
    let first = it.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first && r.chars().count() <= 40 && it.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

type Seg = [[f64; 2]; 2];

/// `clipToLoops(a, b, loops)`: the stretches of segment a→b inside the loops (even-odd).
pub fn clip_to_loops(a: [f64; 2], b: [f64; 2], loops: &[Vec<[f64; 2]>]) -> Vec<Seg> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut ts: Vec<f64> = Vec::new();
    for lp in loops {
        for i in 0..lp.len() {
            let p = lp[i];
            let r = lp[(i + 1) % lp.len()];
            let sp = dx * (p[1] - a[1]) - dy * (p[0] - a[0]);
            let sr = dx * (r[1] - a[1]) - dy * (r[0] - a[0]);
            // half open: a corner on the line is counted once
            if (sp > 0.0) == (sr > 0.0) {
                continue;
            }
            let t = sp / (sp - sr);
            let x = p[0] + (r[0] - p[0]) * t;
            let y = p[1] + (r[1] - p[1]) * t;
            ts.push(((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy));
        }
    }
    js::sort_by(&mut ts, |x, y| x - y);
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < ts.len() {
        let t0 = js::max(0.0, ts[i]);
        let t1 = js::min(1.0, ts[i + 1]);
        if t1 - t0 > 1e-9 {
            out.push([[a[0] + dx * t0, a[1] + dy * t0], [a[0] + dx * t1, a[1] + dy * t1]]);
        }
        i += 2;
    }
    out
}

/// `customSegments(lines, loops, scale, box)`: 0.16 MW.1103: a pattern of an add-on as segments: each family's lines clipped
/// to the loops, dashes cut along the line from its foot point at the origin. A very large cut takes wider spacing (and
/// longer dashes) instead of an endless file.
pub fn custom_segments(lines: &[Family], loops: &[Vec<[f64; 2]>], scale: f64, bx: [f64; 4]) -> Vec<Seg> {
    let [x0, y0, x1, y1] = bx;
    let mut out: Vec<Seg> = Vec::new();
    let cs = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]];
    for f in lines {
        let g = family_geom(f, scale);
        let ds: Vec<f64> = cs.iter().map(|[u, v]| u * g.nx + v * g.ny).collect();
        let ts: Vec<f64> = cs.iter().map(|[u, v]| u * g.dx + v * g.dy).collect();
        let fold_min = |a: &[f64]| a.iter().fold(f64::INFINITY, |m, x| js::min(m, *x));
        let fold_max = |a: &[f64]| a.iter().fold(f64::NEG_INFINITY, |m, x| js::max(m, *x));
        let (lo, hi) = (fold_min(&ds), fold_max(&ds));
        let (ta, tb) = (fold_min(&ts) - g.sp, fold_max(&ts) + g.sp);
        let mut sp = g.sp;
        let mut guard = 0;
        while (hi - lo) / sp > MAX_LINES && sp != 0.0 && guard < 2000 {
            sp *= 2.0;
            guard += 1;
        }
        let mut p = g.on + g.offd;
        guard = 0;
        while f.dash.is_some() && (tb - ta) / p > MAX_LINES && p != 0.0 && guard < 2000 {
            p *= 2.0;
            guard += 1;
        }
        let k = p / js::or(g.on + g.offd, 1.0);
        let mut n = ((lo - g.off) / sp).ceil();
        let mut count = 0usize;
        while n * sp + g.off <= hi && count < GUARD {
            let d = n * sp + g.off;
            let a = [d * g.nx + ta * g.dx, d * g.ny + ta * g.dy];
            let b = [d * g.nx + tb * g.dx, d * g.ny + tb * g.dy];
            for [pp, qq] in clip_to_loops(a, b, loops) {
                if f.dash.is_none() {
                    out.push([pp, qq]);
                    continue;
                }
                let t0 = pp[0] * g.dx + pp[1] * g.dy;
                let t1 = qq[0] * g.dx + qq[1] * g.dy;
                for [r0, r1] in dash_runs(js::min(t0, t1), js::max(t0, t1), g.on * k, g.offd * k) {
                    out.push([[d * g.nx + r0 * g.dx, d * g.ny + r0 * g.dy], [d * g.nx + r1 * g.dx, d * g.ny + r1 * g.dy]]);
                }
            }
            n += 1.0;
            count += 1;
        }
    }
    out
}

/// `hatchSegments(kind, loops, scale, lines)`: segments `[[u, v], [u, v]]` of the hatch of a cap, `loops` in plane coordinates
/// (holes included: even-odd). `lines` are the families of an add-on's pattern (a custom kind draws nothing without them).
pub fn hatch_segments(kind: &str, loops: &[Vec<[f64; 2]>], scale: f64, lines: Option<&[Family]>) -> Vec<Seg> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for lp in loops {
        for [u, v] in lp {
            x0 = js::min(x0, *u);
            y0 = js::min(y0, *v);
            x1 = js::max(x1, *u);
            y1 = js::max(y1, *v);
        }
    }
    if !(x1 > x0) || !(y1 > y0) || kind == "solid" || kind == "none" {
        return Vec::new();
    }
    if is_custom_kind(kind) {
        return match lines {
            Some(l) => custom_segments(l, loops, scale, [x0, y0, x1, y1]),
            None => Vec::new(),
        };
    }
    let mut s = SPACING_M * scale;
    let mut guard = 0;
    while (x1 - x0 + y1 - y0) / s > MAX_LINES && s != 0.0 && guard < 2000 {
        s *= 2.0;
        guard += 1;
    }
    let mut out: Vec<Seg> = Vec::new();
    let fr = |z: f64| z - z.floor();
    // lines u + sign·v = k·s·step
    let slant = |out: &mut Vec<Seg>, sign: f64, step: f64, dashed: bool| {
        let lo = js::min(x0 + sign * y0, x0 + sign * y1);
        let hi = js::max(x1 + sign * y0, x1 + sign * y1);
        let mut k = (lo / (s * step)).ceil();
        let mut count = 0usize;
        while k * s * step <= hi && count < GUARD {
            let c = k * s * step;
            let a = [c - sign * (y0 - s), y0 - s];
            let b = [c - sign * (y1 + s), y1 + s];
            if !dashed {
                out.extend(clip_to_loops(a, b, loops));
            } else {
                let n = ((y1 - y0 + 2.0 * s) / s).ceil();
                let mut i = 0.0;
                while i < n && (i as usize) < GUARD {
                    out.extend(clip_to_loops(
                        [c - sign * (y0 - s + i * s), y0 - s + i * s],
                        [c - sign * (y0 - s + (i + 1.0) * s), y0 - s + (i + 1.0) * s],
                        loops,
                    ));
                    i += 2.0;
                }
            }
            k += 1.0;
            count += 1;
        }
    };
    // rows of a polyline y = base + f(x)
    let rows = |out: &mut Vec<Seg>, period: f64, step: f64, f: &dyn Fn(f64, f64) -> f64| {
        let mut k = (y0 / period).floor() - 1.0;
        let mut count = 0usize;
        while k * period <= y1 + period && count < GUARD {
            let mut prev: Option<[f64; 2]> = None;
            let mut x = x0;
            let mut it = 0usize;
            loop {
                let xm = js::min(x, x1);
                let p = [xm, k * period + f(xm, k)];
                if let Some(pv) = prev {
                    if p[0] > pv[0] {
                        out.extend(clip_to_loops(pv, p, loops));
                    }
                }
                prev = Some(p);
                if x >= x1 || it >= GUARD {
                    break;
                }
                x += step;
                it += 1;
            }
            k += 1.0;
            count += 1;
        }
    };
    match kind {
        "diagonal" => slant(&mut out, 1.0, 1.0, false),
        "crossed" => {
            slant(&mut out, 1.0, 1.0, false);
            slant(&mut out, -1.0, 1.0, false);
        }
        "earth" => slant(&mut out, 1.0, 1.0, true),
        "brick" => {
            let mut k = (y0 / s).floor();
            let mut count = 0usize;
            while k * s <= y1 && count < GUARD {
                out.extend(clip_to_loops([x0 - s, k * s], [x1 + s, k * s], loops));
                let shift = (((k % 2.0) + 2.0) % 2.0) * s;
                let mut m = ((x0 - shift) / (2.0 * s)).floor();
                let mut c2 = 0usize;
                while m * 2.0 * s + shift <= x1 && c2 < GUARD {
                    out.extend(clip_to_loops([m * 2.0 * s + shift, k * s], [m * 2.0 * s + shift, (k + 1.0) * s], loops));
                    m += 1.0;
                    c2 += 1;
                }
                k += 1.0;
                count += 1;
            }
        }
        "wood" => rows(&mut out, 2.0 * s, s, &|x, _| 0.7 * s * ((x / s) * 0.35).jsin() + 0.3 * s * ((x / s) * 0.9).jsin()),
        "insulation" => rows(&mut out, 2.0 * s, s / 0.7, &|x, _| 2.0 * s * (fr((x / s) * 0.35) - 0.5).abs()),
        "concrete" => {
            let cell = s / 0.6;
            let hash = |a: f64, b: f64| fr((a * 127.1 + b * 311.7).jsin() * 43758.5453);
            if ((x1 - x0) / cell) * ((y1 - y0) / cell) <= MAX_LINES * 4.0 {
                let mut iy = (y0 / cell).floor();
                let mut c1 = 0usize;
                while iy * cell <= y1 && c1 < GUARD {
                    let mut ix = (x0 / cell).floor();
                    let mut c2 = 0usize;
                    while ix * cell <= x1 && c2 < GUARD {
                        let cx = (ix + 0.25 + 0.5 * hash(ix, iy)) * cell;
                        let cy = (iy + 0.25 + 0.5 * hash(ix + 7.0, iy + 3.0)) * cell;
                        let r = (0.1 + 0.08 * hash(ix + 3.0, iy + 7.0)) * cell;
                        let t: Vec<[f64; 2]> = (0..3)
                            .map(|i| [cx + r * (f64::from(i) * 2.0944 + ix).jcos(), cy + r * (f64::from(i) * 2.0944 + ix).jsin()])
                            .collect();
                        for i in 0..3 {
                            out.extend(clip_to_loops(t[i], t[(i + 1) % 3], loops));
                        }
                        ix += 1.0;
                        c2 += 1;
                    }
                    iy += 1.0;
                    c1 += 1;
                }
            } else {
                slant(&mut out, 1.0, 2.0, false);
            }
        }
        _ => {}
    }
    out
}
