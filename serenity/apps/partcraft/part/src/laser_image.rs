//! laser/laser-image.js (0.17.0) — pictures for engraving: resample a grey picture to the engraving grid and turn it into burn
//! levels. A picture is grey values, 0 = black … 255 = white, row 0 at the top, `pw × ph` pixels. `'halftone'` and `'newsprint'`
//! are a clustered-dot screen in real units (MW.180); [`screen_spot`] is the share of a screen cell that burns before the point
//! (fu, fv), −0.5 … 0.5 from its middle. `Float32Array` results are `Vec<f32>` and every store into one rounds as the JS does.

use crate::js;

/// `DITHERS`.
pub const DITHERS: [&str; 7] = ["threshold", "floyd", "atkinson", "bayer", "gray", "halftone", "newsprint"];
/// `SCREEN_ANGLE`: degrees.
pub const SCREEN_ANGLE: f64 = 45.0;
/// A screen cell needs about this many engraving rows for its spot to keep its shape.
pub const SCREEN_MIN_ROWS: usize = 4;
const SCREEN_JITTER: f64 = 0.75;
const R2A: f64 = 0.7548776662466927;
const R2B: f64 = 0.5698402909980532;

/// One screen's own settings (`SCREENS[name]`): lines per inch (start, least, most) and the spot shapes it may take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub lpi: f64,
    pub min: f64,
    pub max: f64,
    pub spots: &'static [&'static str],
}
/// `SCREENS[name]` for `halftone` / `newsprint`.
pub fn screen(name: &str) -> Option<Screen> {
    match name {
        "halftone" => Some(Screen { lpi: 60.0, min: 20.0, max: 150.0, spots: &["dot"] }),
        "newsprint" => Some(Screen { lpi: 25.0, min: 10.0, max: 60.0, spots: &["dot", "line", "diamond"] }),
        _ => None,
    }
}

/// `screenSpot(spot, fu, fv)`.
pub fn screen_spot(spot: &str, fu: f64, fv: f64) -> f64 {
    if spot == "line" {
        return js::min(1.0, 2.0 * fv.abs());
    }
    if spot == "diamond" {
        let s = js::min(1.0, 2.0 * js::max(fu.abs(), fv.abs()));
        return s * s;
    }
    let r = js::hypot2(fu, fv);
    let mut a = std::f64::consts::PI * r * r;
    if r > 0.5 {
        a -= 4.0 * (r * r * js::acos(0.5 / r) - 0.5 * js::sqrt(r * r - 0.25));
    }
    js::max(0.0, js::min(1.0, a))
}

fn gv(v: &[f64], i: i64) -> f64 {
    if i < 0 { f64::NAN } else { v.get(i as usize).copied().unwrap_or(f64::NAN) }
}

/// `resample(gray, pw, ph, cols, rows)`: area average when shrinking, nearest when growing.
pub fn resample(gray: &[f64], pw: usize, ph: usize, cols: usize, rows: usize) -> Vec<f32> {
    let mut out = vec![0f32; cols * rows];
    if pw == 0 || ph == 0 || cols == 0 || rows == 0 {
        return out;
    }
    let (sx, sy) = (pw as f64 / cols as f64, ph as f64 / rows as f64);
    for r in 0..rows {
        let (y0, y1) = (r as f64 * sy, (r + 1) as f64 * sy);
        for c in 0..cols {
            let (x0, x1) = (c as f64 * sx, (c + 1) as f64 * sx);
            let v = if sx <= 1.0 && sy <= 1.0 {
                let yy = js::min(ph as f64 - 1.0, ((y0 + y1) / 2.0).floor());
                let xx = js::min(pw as f64 - 1.0, ((x0 + x1) / 2.0).floor());
                gv(gray, (yy * pw as f64 + xx) as i64)
            } else {
                let (mut sum, mut wsum) = (0.0, 0.0);
                let mut j = y0.floor() as i64;
                while (j as f64) < js::min(ph as f64, y1.ceil()) {
                    let wy = js::min(y1, j as f64 + 1.0) - js::max(y0, j as f64);
                    let mut i = x0.floor() as i64;
                    while (i as f64) < js::min(pw as f64, x1.ceil()) {
                        let w = wy * (js::min(x1, i as f64 + 1.0) - js::max(x0, i as f64));
                        sum += w * gv(gray, j * pw as i64 + i);
                        wsum += w;
                        i += 1;
                    }
                    j += 1;
                }
                if wsum > 0.0 { sum / wsum } else { 255.0 }
            };
            if let Some(o) = out.get_mut(r * cols + c) {
                *o = v as f32;
            }
        }
    }
    out
}

const BAYER4: [[f64; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];

/// The options of `dither` (the JS defaults in the `Default`).
#[derive(Debug, Clone, PartialEq)]
pub struct DitherOpts {
    pub method: String,
    pub threshold: f64,
    pub gamma: f64,
    pub invert: bool,
    pub levels: f64,
    pub dx: f64,
    pub dy: f64,
    /// `undefined` = the screen's own
    pub lpi: Option<f64>,
    pub screen_angle: f64,
    pub spot: String,
}
impl Default for DitherOpts {
    fn default() -> Self {
        DitherOpts {
            method: "floyd".into(),
            threshold: 128.0,
            gamma: 1.0,
            invert: false,
            levels: 16.0,
            dx: 0.1,
            dy: 0.1,
            lpi: None,
            screen_angle: SCREEN_ANGLE,
            spot: "dot".into(),
        }
    }
}

fn clamp01(x: f64) -> f64 {
    js::max(0.0, js::min(1.0, x))
}

/// `dither(values, cols, rows, opts)`: burn levels, 0 = no burn … 255 = the layer's full power; row 0 is the top row.
pub fn dither(values: &[f64], cols: usize, rows: usize, o: &DitherOpts) -> Vec<u8> {
    let n = cols * rows;
    let mut out = vec![0u8; n];
    let g = if o.gamma.is_finite() && o.gamma > 0.0 { o.gamma } else { 1.0 };
    let mut dark = vec![0f64; n];
    for (i, d) in dark.iter_mut().enumerate() {
        let mut l = clamp01(gv(values, i as i64) / 255.0);
        if o.invert {
            l = 1.0 - l;
        }
        *d = 1.0 - js::pow(l, g);
    }
    let set = |out: &mut Vec<u8>, i: usize, v: u8| {
        if let Some(c) = out.get_mut(i) {
            *c = v;
        }
    };
    let method = o.method.as_str();
    if method == "threshold" {
        let t = 1.0 - js::max(0.0, js::min(255.0, o.threshold)) / 255.0;
        for (i, d) in dark.iter().enumerate() {
            set(&mut out, i, if *d > t { 255 } else { 0 });
        }
    } else if let Some(sc) = screen(method) {
        let lpi = o.lpi.filter(|l| *l > 0.0).unwrap_or(sc.lpi);
        let pitch = 25.4 / lpi;
        let shape = if sc.spots.contains(&o.spot.as_str()) { o.spot.as_str() } else { "dot" };
        let a = o.screen_angle * std::f64::consts::PI / 180.0;
        let (ca, sa) = (js::cos(a) / pitch, js::sin(a) / pitch);
        for r in 0..rows {
            for c in 0..cols {
                let d = dark.get(r * cols + c).copied().unwrap_or(f64::NAN);
                if !(d > 0.0) {
                    continue;
                }
                let (cf, rf) = (c as f64, r as f64);
                let jx = (cf * R2A + rf * R2B) % 1.0 - 0.5;
                let jy = (cf * R2B + rf * R2A + 0.5) % 1.0 - 0.5;
                let x = (cf + 0.5 + jx * SCREEN_JITTER) * o.dx;
                let y = -(rf + 0.5 + jy * SCREEN_JITTER) * o.dy;
                let u = x * ca + y * sa;
                let v = y * ca - x * sa;
                let burn = d >= 1.0 || screen_spot(shape, u - u.floor() - 0.5, v - v.floor() - 0.5) < d;
                set(&mut out, r * cols + c, if burn { 255 } else { 0 });
            }
        }
    } else if method == "bayer" {
        for r in 0..rows {
            for c in 0..cols {
                let b = BAYER4.get(r % 4).and_then(|row| row.get(c % 4)).copied().unwrap_or(f64::NAN);
                let d = dark.get(r * cols + c).copied().unwrap_or(f64::NAN);
                set(&mut out, r * cols + c, if d > (b + 0.5) / 16.0 { 255 } else { 0 });
            }
        }
    } else if method == "gray" {
        let fl = o.levels.floor();
        let lv = if fl != 0.0 && !fl.is_nan() { fl } else { 16.0 };
        let nn = js::max(2.0, js::min(256.0, lv));
        for (i, d) in dark.iter().enumerate() {
            set(&mut out, i, js::round(js::round(d * (nn - 1.0)) / (nn - 1.0) * 255.0) as u8);
        }
    } else {
        let atk = method == "atkinson";
        let mut e = dark.clone();
        for r in 0..rows {
            let fwd = r % 2 == 0;
            let d: i64 = if fwd { 1 } else { -1 };
            for k in 0..cols {
                let c = if fwd { k } else { cols - 1 - k };
                let i = r * cols + c;
                let v = e.get(i).copied().unwrap_or(f64::NAN);
                let on = v >= 0.5;
                set(&mut out, i, if on { 255 } else { 0 });
                let err = v - if on { 1.0 } else { 0.0 };
                let mut add = |dc: i64, dr: i64, w: f64| {
                    let (cc, rr) = (c as i64 + dc, r as i64 + dr);
                    if cc >= 0 && cc < cols as i64 && rr < rows as i64 {
                        if let Some(x) = e.get_mut((rr as usize) * cols + cc as usize) {
                            *x += err * w;
                        }
                    }
                };
                if atk {
                    for (dc, dr) in [(d, 0), (2 * d, 0), (-d, 1), (0, 1), (d, 1), (0, 2)] {
                        add(dc, dr, 1.0 / 8.0);
                    }
                } else {
                    add(d, 0, 7.0 / 16.0);
                    add(-d, 1, 3.0 / 16.0);
                    add(0, 1, 5.0 / 16.0);
                    add(d, 1, 1.0 / 16.0);
                }
            }
        }
    }
    out
}

/// `runs(levels, cols, rows, row)`: the runs of equal level along one row (c1 exclusive), zeros included: (c0, c1, level).
pub fn runs(levels: &[u8], cols: usize, _rows: usize, row: usize) -> Vec<(usize, usize, u8)> {
    let mut out = Vec::new();
    let o = row * cols;
    let lv = |i: usize| levels.get(i).copied();
    let mut c0 = 0usize;
    for c in 1..=cols {
        if c == cols || lv(o + c) != lv(o + c0) {
            out.push((c0, c, lv(o + c0).unwrap_or(0)));
            c0 = c;
        }
    }
    out
}

/// A box in mm, y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box4 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// `coverage(loops, box, cols, rows, {side, feather})`: 0 … 1 per cell, row 0 at the top of `box`. `loops` = closed point lists.
/// A cell is in when a ray from its centre crosses the loops an odd number of times; side `"outside"` flips it. With `feather` (mm)
/// the value ramps from 0 at the edge of the wanted region to 1 at `feather` mm inside it (a two-pass chamfer).
pub fn coverage(loops: &[Vec<(f64, f64)>], b: Box4, cols: usize, rows: usize, side: &str, feather: f64) -> Vec<f32> {
    let n = cols * rows;
    let mut inn = vec![0u8; n];
    let (dx, dy) = ((b.x1 - b.x0) / cols as f64, (b.y1 - b.y0) / rows as f64);
    for r in 0..rows {
        let y = b.y1 - (r as f64 + 0.5) * dy;
        let mut xs: Vec<f64> = Vec::new();
        for pts in loops {
            let m = pts.len();
            for i in 0..m {
                let (Some(&(ax, ay)), Some(&(bx, by))) = (pts.get(i), pts.get((i + 1) % m)) else { continue };
                if (ay <= y) != (by <= y) {
                    xs.push(ax + (y - ay) / (by - ay) * (bx - ax));
                }
            }
        }
        xs.sort_by(|p, q| (p - q).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut k = 0;
        while k + 1 < xs.len() {
            let c0 = js::max(0.0, ((xs.get(k).copied().unwrap_or(f64::NAN) - b.x0) / dx - 0.5).ceil());
            let c1 = js::min(cols as f64 - 1.0, ((xs.get(k + 1).copied().unwrap_or(f64::NAN) - b.x0) / dx - 0.5).ceil() - 1.0);
            let mut c = c0;
            while c <= c1 {
                if let Some(x) = inn.get_mut(r * cols + c as usize) {
                    *x = 1;
                }
                c += 1.0;
            }
            k += 2;
        }
    }
    let want = if side == "outside" { 0 } else { 1 };
    let mut out: Vec<f32> = inn.iter().map(|&v| if v == want { 1.0 } else { 0.0 }).collect();
    if feather > 0.0 {
        let cell = js::min(dx, dy);
        let far = 1e9f64;
        let mut d: Vec<f32> = out.iter().map(|&v| if v != 0.0 { far as f32 } else { 0.0 }).collect();
        let at = |d: &[f32], r: i64, c: i64| -> f64 {
            if r < 0 || c < 0 || r >= rows as i64 || c >= cols as i64 {
                far
            } else {
                f64::from(d.get(r as usize * cols + c as usize).copied().unwrap_or(0.0))
            }
        };
        let w2 = std::f64::consts::SQRT_2;
        for r in 0..rows as i64 {
            for c in 0..cols as i64 {
                let i = r as usize * cols + c as usize;
                let cur = f64::from(d.get(i).copied().unwrap_or(0.0));
                if cur != 0.0 {
                    let v = js::min(
                        js::min(js::min(js::min(cur, at(&d, r, c - 1) + 1.0), at(&d, r - 1, c) + 1.0), at(&d, r - 1, c - 1) + w2),
                        at(&d, r - 1, c + 1) + w2,
                    );
                    if let Some(x) = d.get_mut(i) {
                        *x = v as f32;
                    }
                }
            }
        }
        for r in (0..rows as i64).rev() {
            for c in (0..cols as i64).rev() {
                let i = r as usize * cols + c as usize;
                let cur = f64::from(d.get(i).copied().unwrap_or(0.0));
                if cur != 0.0 {
                    let v = js::min(
                        js::min(js::min(js::min(cur, at(&d, r, c + 1) + 1.0), at(&d, r + 1, c) + 1.0), at(&d, r + 1, c + 1) + w2),
                        at(&d, r + 1, c - 1) + w2,
                    );
                    if let Some(x) = d.get_mut(i) {
                        *x = v as f32;
                    }
                }
            }
        }
        for (i, o) in out.iter_mut().enumerate() {
            if *o != 0.0 {
                let di = f64::from(d.get(i).copied().unwrap_or(0.0));
                *o = if di >= far { 1.0 } else { js::min(1.0, (di - 0.5) * cell / feather) as f32 };
            }
        }
    }
    out
}

/// `maskLevels(levels, cols, rows, coverage)`: burn levels multiplied by the coverage (rounded to whole levels).
pub fn mask_levels(levels: &[u8], cols: usize, rows: usize, cov: &[f32]) -> Vec<u8> {
    (0..cols * rows)
        .map(|i| js::round(f64::from(levels.get(i).copied().unwrap_or(0)) * f64::from(cov.get(i).copied().unwrap_or(f32::NAN))) as u8)
        .collect()
}

/// `depthSteps(values, cols, rows, {steps = 4, deep = 'dark', gamma = 1, invert = false})`: `steps` masks (1 = burn); step k
/// (1-based) burns where depth > (k − 1) / steps, so every later mask is a subset of the one before.
pub fn depth_steps(values: &[f64], cols: usize, rows: usize, steps: f64, deep: &str, gamma: f64, invert: bool) -> Vec<Vec<u8>> {
    let fl = steps.floor();
    let n = js::max(1.0, js::min(64.0, if fl != 0.0 && !fl.is_nan() { fl } else { 1.0 })) as usize;
    let g = if gamma.is_finite() && gamma > 0.0 { gamma } else { 1.0 };
    let mut out = vec![vec![0u8; cols * rows]; n];
    for i in 0..cols * rows {
        let mut l = clamp01(gv(values, i as i64) / 255.0);
        if invert {
            l = 1.0 - l;
        }
        let d = if deep == "light" { js::pow(l, g) } else { 1.0 - js::pow(l, g) };
        for k in 1..=n {
            if d > (k as f64 - 1.0) / n as f64 {
                if let Some(x) = out.get_mut(k - 1).and_then(|m| m.get_mut(i)) {
                    *x = 1;
                }
            } else {
                break;
            }
        }
    }
    out
}
