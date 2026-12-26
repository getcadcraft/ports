//! four-views.js — four views in one picture (0.14 MW.282): the figures behind it (the layout, the cameras, a round
//! scale-bar length) and the pixel pass that shades creases and draws the outline. No DOM, no three.js; the drawing
//! (four-views-gl.js) and the window (four-views-dialog.js) are not ported.
//!
//! Numbers are 64-bit until the pixels are written; the depth/normal image is read and the working planes kept as
//! `f32` like the JS `Float32Array`s. Spec gap: the corner name is looked up in the four known names only (JS also
//! reads `Object.prototype` words such as "constructor", which then fall back to "front-right" here as well).

use cc_m3d::jsmath::{JsMath, fd_cos, fd_sin};
use cc_m3d::vec::{P3, add, mul, norm, sub};
use serde_json::Value;

use crate::camera::{Box3, Camera, view_dir};
use crate::js::{hypot, jmax, jmin, round};

pub const SIZES: [[u32; 2]; 3] = [[1600, 1200], [2400, 1800], [3200, 2400]];
pub const BACKGROUNDS: [&str; 3] = ["white", "view", "clear"];
pub const CELLS: [&str; 4] = ["front", "right", "top", "corner"];
const FOV: f64 = 35.0;
const SLACK: f64 = 0.94;

/// `CORNERS[name]`.
pub fn corner_dir(name: &str) -> Option<P3> {
    Some(match name {
        "front-right" => [1.0, -1.15, 0.85],
        "front-left" => [-1.0, -1.15, 0.85],
        "back-right" => [1.0, 1.15, 0.85],
        "back-left" => [-1.0, 1.15, 0.85],
        _ => return None,
    })
}
pub const CORNER_NAMES: [&str; 4] = ["front-right", "front-left", "back-right", "back-left"];

/// A round length: the largest 1, 2 or 5 × 10^k that is not more than `m` meters (feet when imperial). → meters.
pub fn nice_length(m: f64, imperial: bool) -> f64 {
    let unit = if imperial { 0.3048 } else { 1.0 };
    let v = m / unit;
    if !(v > 0.0) || !v.is_finite() {
        return 0.0;
    }
    let k = libm::log10(v).floor();
    let base = 10f64.jpow(k);
    let f = v / base;
    let step = if f >= 5.0 {
        5.0
    } else if f >= 2.0 {
        2.0
    } else {
        1.0
    };
    step * base * unit
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub x: f64,
    pub y: f64,
    pub want: f64,
    pub scale: f64,
}
#[derive(Clone, Debug)]
pub struct Cell {
    pub id: &'static str,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub box_: Rect,
    pub flat: bool,
    pub ext: Option<[f64; 2]>,
    pub label: Option<[f64; 2]>,
    pub bar: Option<Bar>,
    pub cam: Value,
    pub near: f64,
    pub far: f64,
    pub px_per_m: f64,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub width: f64,
    pub height: f64,
    pub cells: Vec<Cell>,
    pub scale: f64,
    pub gap: f64,
    pub margin: f64,
    pub radius: f64,
    pub centre: P3,
    pub label_h: f64,
    pub bar_h: f64,
}

/// `planViews` options (the JS defaults in [`Default`]).
#[derive(Clone, Debug)]
pub struct PlanOpts {
    pub width: f64,
    pub height: f64,
    pub corner: String,
    pub persp: bool,
    pub names: bool,
    pub scale_bar: bool,
}
impl Default for PlanOpts {
    fn default() -> Self {
        Self { width: 1600.0, height: 1200.0, corner: "front-right".into(), persp: true, names: true, scale_bar: true }
    }
}

/// `planViews(bbox, opts)`.
pub fn plan_views(bb: &Box3, o: &PlanOpts) -> Plan {
    let (w_px, h_px) = (round(o.width), round(o.height));
    let margin = round(w_px * 0.025);
    let gap = round(w_px * 0.015);
    let cw = ((w_px - 2.0 * margin - gap) / 2.0).floor();
    let ch = ((h_px - 2.0 * margin - gap) / 2.0).floor();
    let pad = round(cw * 0.03);
    let label_h = if o.names { round(ch * 0.075) } else { 0.0 };
    let bar_h = if o.scale_bar { round(ch * 0.085) } else { 0.0 };
    let size = [bb.max[0] - bb.min[0], bb.max[1] - bb.min[1], bb.max[2] - bb.min[2]];
    let centre = mul(add(bb.min, bb.max), 0.5);
    let radius = jmax(hypot(&size) / 2.0, 1e-6);
    // (cell, at, axes)
    type CellSpec = (&'static str, [f64; 2], Option<[usize; 2]>);
    let spec: [CellSpec; 4] = [
        ("front", [0.0, 0.0], Some([0, 2])),
        ("right", [1.0, 0.0], Some([1, 2])),
        ("top", [0.0, 1.0], Some([0, 1])),
        ("corner", [1.0, 1.0], None),
    ];
    let mut cells: Vec<Cell> = spec
        .iter()
        .map(|(id, at, axes)| {
            let flat = *id != "corner";
            let x = margin + at[0] * (cw + gap);
            let y = margin + at[1] * (ch + gap);
            let box_ =
                Rect { x: x + pad, y: y + pad + label_h, w: cw - 2.0 * pad, h: ch - 2.0 * pad - label_h - if flat { bar_h } else { 0.0 } };
            Cell {
                id,
                x,
                y,
                w: cw,
                h: ch,
                box_,
                flat,
                ext: axes.map(|a| [size[a[0]], size[a[1]]]),
                label: if o.names { Some([x + pad, y + pad]) } else { None },
                bar: None,
                cam: Value::Null,
                near: 0.0,
                far: 0.0,
                px_per_m: 0.0,
            }
        })
        .collect();
    let mut scale = f64::INFINITY;
    for c in cells.iter().filter(|c| c.flat) {
        if let Some(ext) = c.ext {
            for (k, e) in ext.iter().enumerate() {
                if *e > 1e-12 {
                    scale = jmin(scale, (if k == 0 { c.box_.w } else { c.box_.h }) * SLACK / e);
                }
            }
        }
    }
    if !scale.is_finite() {
        scale = 100.0;
    }
    for c in &mut cells {
        let mut cam = Camera::new();
        cam.fov = FOV;
        cam.set_size(c.box_.w, c.box_.h);
        if c.flat {
            cam.persp = false;
            let d = norm(view_dir(c.id).unwrap_or([0.0, -1.0, 0.0]));
            let dist = (c.box_.h / scale) / (2.0 * libm::tan((FOV * std::f64::consts::PI) / 360.0));
            cam.target = centre;
            cam.eye = add(centre, mul(d, dist));
            cam.clip(radius);
        } else {
            cam.persp = o.persp;
            let dir = corner_dir(&o.corner).or_else(|| corner_dir("front-right")).unwrap_or([1.0, -1.15, 0.85]);
            cam.fit(Some(&Box3 { min: bb.min, max: bb.max }), Some(norm(dir)));
            fit_corner(&mut cam, bb, &c.box_);
            cam.clip(radius);
        }
        c.cam = cam.to_json();
        c.near = cam.near;
        c.far = cam.far;
        c.px_per_m = if c.flat { scale } else { c.box_.h / jmax(cam.height(), 1e-9) };
        if c.flat && o.scale_bar {
            let want = nice_length(c.box_.w * 0.3 / scale, false);
            c.bar = Some(Bar { x: c.box_.x, y: c.box_.y + c.box_.h + round(bar_h * 0.35), want, scale });
        }
    }
    Plan { width: w_px, height: h_px, cells, scale, gap, margin, radius, centre, label_h, bar_h }
}

/// Bring the corner camera in (or out) and move its target so the eight corners of the model fill `box_` (SLACK of it)
/// and sit in its middle. A few rounds: the perspective view is not exactly proportional to the distance.
pub fn fit_corner(cam: &mut Camera, bb: &Box3, box_: &Rect) {
    let mut corners: Vec<P3> = Vec::with_capacity(8);
    for x in [bb.min[0], bb.max[0]] {
        for y in [bb.min[1], bb.max[1]] {
            for z in [bb.min[2], bb.max[2]] {
                corners.push([x, y, z]);
            }
        }
    }
    for _round in 0..10 {
        cam.set_size(box_.w, box_.h);
        let big = jmax(jmax(bb.max[0] - bb.min[0], bb.max[1] - bb.min[1]), bb.max[2] - bb.min[2]);
        cam.clip(big * 2.0);
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        let mut behind = false;
        for p in &corners {
            match cam.project(*p) {
                None => {
                    cam.eye = add(cam.target, mul(norm(sub(cam.eye, cam.target)), cam.distance() * 1.5));
                    behind = true;
                    break;
                }
                Some(q) => {
                    x0 = jmin(x0, q[0]);
                    x1 = jmax(x1, q[0]);
                    y0 = jmin(y0, q[1]);
                    y1 = jmax(y1, q[1]);
                }
            }
        }
        if behind {
            continue;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let f = jmax(jmax(w / (box_.w * SLACK), h / (box_.h * SLACK)), 1e-9);
        let ax = cam.axes();
        let ppm = if cam.persp {
            box_.h / (2.0 * cam.distance() * libm::tan((cam.fov * std::f64::consts::PI) / 360.0))
        } else {
            box_.h / cam.height()
        };
        let dx = ((x0 + x1) / 2.0 - box_.w / 2.0) / ppm;
        let dy = -((y0 + y1) / 2.0 - box_.h / 2.0) / ppm;
        let shift = add(mul(ax.x, dx), mul(ax.y, dy));
        cam.target = add(cam.target, shift);
        cam.eye = add(cam.eye, shift);
        let dir = norm(sub(cam.eye, cam.target));
        cam.eye = add(cam.target, mul(dir, cam.distance() * f));
        if (f - 1.0).abs() < 1e-3 && dx.abs() * ppm < 0.5 && dy.abs() * ppm < 0.5 {
            break;
        }
    }
}

/// `usable(bb)`: is there a model to picture?
pub fn usable(bb: Option<&Box3>) -> bool {
    bb.is_some_and(|b| b.min.iter().chain(b.max.iter()).all(|x| x.is_finite()))
}

const KERNEL_N: usize = 10;

/// AO kernels: N points on a spiral in a disk of radius 1, in 16 turns (one per pixel of a 4 × 4 tile).
fn kernels() -> Vec<[f64; KERNEL_N * 2]> {
    (0..16)
        .map(|t| {
            let a0 = (f64::from(t) / 16.0) * std::f64::consts::PI * 2.0;
            let mut pts = [0f64; KERNEL_N * 2];
            for i in 0..KERNEL_N {
                let r = ((i as f64 + 0.6) / KERNEL_N as f64).sqrt();
                let a = a0 + i as f64 * 2.399963229728653;
                pts[2 * i] = fd_cos(a) * r;
                pts[2 * i + 1] = fd_sin(a) * r;
            }
            pts
        })
        .collect()
}

/// `shadeView` input: `color` and `packed` are RGBA bytes, rows from the top.
#[derive(Clone, Debug)]
pub struct ShadeIn<'a> {
    pub color: &'a [u8],
    pub packed: &'a [u8],
    pub w: usize,
    pub h: usize,
    pub zmin: f64,
    pub range: f64,
    pub px_per_m: f64,
    pub radius: f64,
    pub line: f64,
    pub strength: f64,
    pub ink: [f64; 3],
    pub persp: bool,
    pub mid_z: f64,
}
impl<'a> ShadeIn<'a> {
    /// The JS defaults: line 2, strength 0.8, ink [27, 36, 48], parallel, midZ 0.
    pub fn new(color: &'a [u8], packed: &'a [u8], w: usize, h: usize) -> Self {
        Self {
            color,
            packed,
            w,
            h,
            zmin: 0.0,
            range: 0.0,
            px_per_m: 1.0,
            radius: 1.0,
            line: 2.0,
            strength: 0.8,
            ink: [27.0, 36.0, 48.0],
            persp: false,
            mid_z: 0.0,
        }
    }
}

/// RGBA bytes with alpha 255 where the model is (or its outline) and 0 elsewhere, and the pixels the model covers.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaded {
    pub rgba: Vec<u8>,
    pub covered: usize,
}

#[inline]
fn f32r(x: f64) -> f64 {
    f64::from(x as f32)
}

/// `shadeView(...)`: soft shading in corners and creases (an ambient-occlusion pass over the depth) and a dark outline round
/// the shape and along its sharp edges.
pub fn shade_view(s: &ShadeIn) -> Shaded {
    let (w, h) = (s.w, s.h);
    let n = w * h;
    let byte = |buf: &[u8], k: usize| f64::from(buf.get(k).copied().unwrap_or(0));
    let mut z = vec![0f64; n];
    let mut nx = vec![0f64; n];
    let mut ny = vec![0f64; n];
    let mut fg = vec![false; n];
    let mut covered = 0usize;
    for i in 0..n {
        let v = byte(s.packed, 4 * i) * 256.0 + byte(s.packed, 4 * i + 1);
        if v >= 65535.0 {
            continue;
        }
        fg[i] = true;
        covered += 1;
        z[i] = f32r(s.zmin + (v / 65535.0) * s.range);
        nx[i] = f32r(byte(s.packed, 4 * i + 2) / 127.5 - 1.0);
        ny[i] = f32r(byte(s.packed, 4 * i + 3) / 127.5 - 1.0);
    }
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let fpx = s.px_per_m * jmax(s.mid_z, 1e-9);
    let plane_z = |i: usize, x: f64, y: f64, sx: f64, sy: f64| -> f64 {
        let (a, b) = (nx[i], ny[i]);
        let c = jmax(0.15, jmax(0.0, 1.0 - a * a - b * b).sqrt());
        if !s.persp {
            return z[i] + (a * (sx - x) - b * (sy - y)) / (s.px_per_m * c);
        }
        let di = a * (x - cx) / fpx - b * (y - cy) / fpx - c;
        let dj = a * (sx - cx) / fpx - b * (sy - cy) / fpx - c;
        if dj.abs() < 1e-6 { z[i] } else { z[i] * di / dj }
    };
    let r = jmax(3.0, jmin(64.0, round(jmin(s.radius * 0.12 * s.px_per_m, jmin(w as f64, h as f64) * 0.1))));
    let world_r = r / jmax(s.px_per_m, 1e-9);
    let lo = jmax(world_r * 0.04, s.radius * 1e-4);
    let hi_range = world_r * 1.6;
    let ks = kernels();
    let mut ao = vec![0f64; n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !fg[i] {
                continue;
            }
            let k = &ks[(y & 3) * 4 + (x & 3)];
            let mut occ = 0.0;
            for t in 0..KERNEL_N {
                let sx = x as f64 + round(k[2 * t] * r);
                let sy = y as f64 + round(k[2 * t + 1] * r);
                if sx < 0.0 || sy < 0.0 || sx >= w as f64 || sy >= h as f64 {
                    continue;
                }
                let j = sy as usize * w + sx as usize;
                if !fg[j] {
                    continue;
                }
                let dz = plane_z(i, x as f64, y as f64, sx, sy) - z[j];
                if dz > lo && dz < hi_range {
                    occ += 1.0 - dz / hi_range;
                }
            }
            ao[i] = f32r(occ / KERNEL_N as f64);
        }
    }
    // a small blur over the model only
    let mut blurred = vec![0f64; n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !fg[i] {
                continue;
            }
            let (mut sum, mut cnt) = (0.0, 0.0);
            for dy in -2i64..=2 {
                for dx in -2i64..=2 {
                    let (yy, xx) = (y as i64 + dy, x as i64 + dx);
                    if yy < 0 || xx < 0 || yy >= h as i64 || xx >= w as i64 {
                        continue;
                    }
                    let j = yy as usize * w + xx as usize;
                    if fg[j] {
                        sum += ao[j];
                        cnt += 1.0;
                    }
                }
            }
            blurred[i] = f32r(sum / cnt);
        }
    }
    let ao = blurred;
    // the outline: the edge of the shape, a step in depth, a turn of the surface
    let mut edge = vec![0f64; n];
    let step_z = jmax(s.radius * 0.012, 1.5 / jmax(s.px_per_m, 1e-9));
    let cos_crease = fd_cos((30.0 * std::f64::consts::PI) / 180.0);
    let flat_z = |a: f64, b: f64| jmax(0.0, 1.0 - a * a - b * b).sqrt();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !fg[i] {
                continue;
            }
            let mut e = 0.0f64;
            let nb: [(i64, i64); 4] =
                [(x as i64 + 1, y as i64), (x as i64 - 1, y as i64), (x as i64, y as i64 + 1), (x as i64, y as i64 - 1)];
            for (xx, yy) in nb {
                if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 {
                    e = 1.0;
                    continue;
                }
                let j = yy as usize * w + xx as usize;
                if !fg[j] {
                    e = 1.0;
                    continue;
                }
                if plane_z(i, x as f64, y as f64, xx as f64, yy as f64) - z[j] > step_z {
                    e = 1.0;
                    continue;
                }
                if xx > x as i64 || yy > y as i64 {
                    let d = nx[i] * nx[j] + ny[i] * ny[j] + flat_z(nx[i], ny[i]) * flat_z(nx[j], ny[j]);
                    if d < cos_crease {
                        e = jmax(e, 0.9);
                    }
                }
            }
            edge[i] = f32r(e);
        }
    }
    let grow = jmax(0.0, ((s.line - 1.0) / 2.0).floor());
    let mut marks = edge.clone();
    if grow > 0.0 {
        let g = grow as i64;
        let mut tmp = vec![0f64; n];
        let mut out = vec![0f64; n];
        for y in 0..h {
            for x in 0..w {
                let mut m = 0.0f64;
                for d in -g..=g {
                    let xx = x as i64 + d;
                    if xx >= 0 && xx < w as i64 {
                        m = jmax(m, edge[y * w + xx as usize]);
                    }
                }
                tmp[y * w + x] = f32r(m);
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut m = 0.0f64;
                for d in -g..=g {
                    let yy = y as i64 + d;
                    if yy >= 0 && yy < h as i64 {
                        m = jmax(m, tmp[yy as usize * w + x]);
                    }
                }
                out[y * w + x] = f32r(m);
            }
        }
        marks = out;
    }
    let mut rgba = vec![0u8; n * 4];
    for i in 0..n {
        let o = 4 * i;
        if !fg[i] && marks[i] <= 0.0 {
            continue;
        }
        let dark = if fg[i] { 1.0 - s.strength * jmin(1.0, ao[i] * 1.7) } else { 1.0 };
        let e = jmin(1.0, marks[i] * 0.95);
        for c in 0..3 {
            let v = round((byte(s.color, o + c) * dark) * (1.0 - e) + s.ink[c] * e);
            rgba[o + c] = if v.is_nan() { 0 } else { jmax(0.0, jmin(255.0, v)) as u8 };
        }
        rgba[o + 3] = 255;
    }
    Shaded { rgba, covered }
}
