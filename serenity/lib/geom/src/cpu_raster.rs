//! cpu-raster.js (0.17.0; the JS file is `lib/safegfx`'s canonical copy, shipped by every app that draws the 3D view on the processor): a small triangle,
//! line and point rasteriser with a depth and a stencil buffer. It takes plain data (no GPU, no DOM): geometry (positions, optional index and per-vertex
//! colours), and a job (picture size, clear colour, projection, a list of items).
//!
//! The arithmetic is the JS's, in `f64`, in the same order; the picture is 8 bit RGBA written the way a `Uint8ClampedArray` takes a number (clamped, ties
//! to even). The JS runs as a generator that yields every `step` primitives so a worker can be interrupted; here the same points call a callback
//! ([`rasterize`]). The worker shell at the end of the JS file (messages, time slices) is not here.

// The comparisons are written as the JS has them (`!(z <= depth)` is true for NaN, which `z > depth` is not).
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::too_many_arguments)]

use std::collections::HashMap;

/// GL's `KEEP`.
pub const KEEP: i64 = 7680;
/// `ZERO`.
pub const ZERO: i64 = 0;
/// `REPLACE`.
pub const REPLACE: i64 = 7681;
/// `INCR`.
pub const INCR: i64 = 7682;
/// `DECR`.
pub const DECR: i64 = 7683;
/// `INCR_WRAP`.
pub const INCR_WRAP: i64 = 34055;
/// `DECR_WRAP`.
pub const DECR_WRAP: i64 = 34056;

/// `stencilPass(f, ref, v)`: does the stencil test with function `f` (a GL enum: NEVER 512, LESS 513, EQUAL 514, LEQUAL 515, GREATER 516,
/// NOTEQUAL 517, GEQUAL 518, ALWAYS 519; anything else passes) let a pixel with stencil value `v` through against `ref`?
pub fn stencil_pass(f: i64, ref_: i64, v: i64) -> bool {
    match f {
        519 => true,
        517 => ref_ != v,
        514 => ref_ == v,
        512 => false,
        513 => ref_ < v,
        515 => ref_ <= v,
        516 => ref_ > v,
        518 => ref_ >= v,
        _ => true,
    }
}

/// `stencilDo(op, ref, v)`: the stencil value after operation `op`.
pub fn stencil_do(op: i64, ref_: i64, v: i64) -> i64 {
    match op {
        KEEP => v,
        ZERO => 0,
        REPLACE => ref_,
        INCR => 255.min(v + 1),
        DECR => 0.max(v - 1),
        INCR_WRAP => (v + 1) & 255,
        DECR_WRAP => (v - 1) & 255,
        _ => v,
    }
}

/// A `Uint8ClampedArray` store: clamped to 0..255, ties to even, NaN is 0.
fn clamp8(x: f64) -> u8 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= 255.0 {
        return 255;
    }
    let f = x.floor();
    let d = x - f;
    let r = if d < 0.5 {
        f
    } else if d > 0.5 {
        f + 1.0
    } else if f % 2.0 == 0.0 {
        f
    } else {
        f + 1.0
    };
    r as u8
}

/// A `Uint8Array` store of an integer: modulo 256.
fn wrap8(x: i64) -> u8 {
    x.rem_euclid(256) as u8
}

/// `g(a, i)`: element `i`, NaN beyond the end (JS reads `undefined`, which computes as NaN).
fn g(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}

/// A geometry: `pos` xyz triples, `index` (none = every vertex in order), `color` sRGB 0..255 per vertex.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub pos: Vec<f32>,
    pub index: Option<Vec<u32>>,
    pub color: Option<Vec<f32>>,
}

/// `kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Tri,
    Line,
    Point,
}

/// `mode` of lines: `soup` (pairs), `strip`, `loop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Soup,
    Strip,
    Loop,
}

/// An item's stencil state: `{ func, ref, mask, fail, zfail, zpass }` (GL enums as integers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stencil {
    pub func: i64,
    pub ref_: i64,
    pub mask: i64,
    pub fail: i64,
    pub zfail: i64,
    pub zpass: i64,
}

/// One thing to draw.
#[derive(Clone, Debug)]
pub struct Item {
    /// The geometry's key.
    pub g: String,
    pub kind: Kind,
    pub mode: Mode,
    /// View × model, column-major.
    pub mv: [f64; 16],
    /// The model matrix (read only with `planes`; the JS requires it then).
    pub model: [f64; 16],
    /// World planes `[nx, ny, nz, c]`, kept where `n·p + c ≥ 0`.
    pub planes: Vec<[f64; 4]>,
    /// True: kept where ANY plane keeps it.
    pub any: bool,
    pub start: usize,
    /// None: to the end.
    pub count: Option<usize>,
    pub color: [f64; 3],
    pub opacity: f64,
    /// Use the geometry's colours.
    pub vc: bool,
    pub lit: bool,
    /// 0 front, 1 back, 2 both.
    pub side: u8,
    pub flip: bool,
    pub width: f64,
    pub depth_test: bool,
    pub depth_write: bool,
    pub color_write: bool,
    pub stencil: Option<Stencil>,
    pub clear_stencil: bool,
    pub clear_stencil_before: bool,
}

/// A job: picture size, clear colour (r, g, b, a 0..255), projection (column-major) and the items.
#[derive(Clone, Debug)]
pub struct Job {
    pub w: usize,
    pub h: usize,
    pub clear: [f64; 4],
    pub proj: [f64; 16],
    pub items: Vec<Item>,
}

/// `makeBuffers()` / the buffers a run draws into: RGBA bytes, depth (f64), stencil.
#[derive(Clone, Debug, Default)]
pub struct Buffers {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
    pub depth: Vec<f64>,
    pub stencil: Vec<u8>,
}

/// `makeBuffers()`.
pub fn make_buffers() -> Buffers {
    Buffers::default()
}

type Vert = Vec<f64>;

struct Raster<'a> {
    w: usize,
    h: usize,
    p: [f64; 16],
    ortho: bool,
    data: &'a mut [u8],
    depth: &'a mut [f64],
    sten: &'a mut [u8],
    // the current item
    depth_test: bool,
    depth_write: bool,
    color_write: bool,
    side: u8,
    flip: bool,
    width: f64,
    alpha: f64,
    st: Option<Stencil>,
}

fn px(x: f64, iw: f64, w: usize) -> f64 {
    (x * iw * 0.5 + 0.5) * w as f64
}
fn py(y: f64, iw: f64, h: usize) -> f64 {
    (0.5 - y * iw * 0.5) * h as f64
}

impl Raster<'_> {
    /// One pixel of the current item.
    fn put(&mut self, at: usize, z: f64, r: f64, gr: f64, b: f64) {
        let dz = self.depth.get(at).copied().unwrap_or(f64::NAN);
        if let Some(st) = self.st {
            let v = i64::from(self.sten.get(at).copied().unwrap_or(0));
            if !stencil_pass(st.func, st.ref_ & st.mask, v & st.mask) {
                if let Some(s) = self.sten.get_mut(at) {
                    *s = wrap8(stencil_do(st.fail, st.ref_, v));
                }
                return;
            }
            if self.depth_test && !(z <= dz) {
                if let Some(s) = self.sten.get_mut(at) {
                    *s = wrap8(stencil_do(st.zfail, st.ref_, v));
                }
                return;
            }
            if let Some(s) = self.sten.get_mut(at) {
                *s = wrap8(stencil_do(st.zpass, st.ref_, v));
            }
        } else if self.depth_test && !(z <= dz) {
            return;
        }
        if !self.color_write {
            if self.depth_write
                && self.depth_test
                && let Some(d) = self.depth.get_mut(at)
            {
                *d = z;
            }
            return;
        }
        let o = at * 4;
        let Some(px4) = self.data.get_mut(o..o + 4) else { return };
        if self.alpha >= 1.0 {
            px4.copy_from_slice(&[clamp8(r), clamp8(gr), clamp8(b), 255]);
            if self.depth_write
                && let Some(d) = self.depth.get_mut(at)
            {
                *d = z;
            }
        } else {
            let alpha = self.alpha;
            let &mut [c0, c1, c2, c3] = px4 else { return };
            let under = f64::from(c3) / 255.0;
            let out = alpha + under * (1.0 - alpha);
            let k = under * (1.0 - alpha);
            px4.copy_from_slice(&[
                clamp8((r * alpha + f64::from(c0) * k) / out),
                clamp8((gr * alpha + f64::from(c1) * k) / out),
                clamp8((b * alpha + f64::from(c2) * k) / out),
                clamp8(out * 255.0),
            ]);
        }
    }

    /// A triangle whose corners `a, b, c` = `[cx, cy, cz, cw, r, g, b]` in clip space, all in front of the near plane.
    fn triangle(&mut self, a: &[f64], b: &[f64], c: &[f64], col: [f64; 3], vc: bool) {
        let (w, h) = (self.w, self.h);
        let (ia, ib, ic) = (1.0 / g(a, 3), 1.0 / g(b, 3), 1.0 / g(c, 3));
        let (x0, y0) = (px(g(a, 0), ia, w), py(g(a, 1), ia, h));
        let (x1, y1) = (px(g(b, 0), ib, w), py(g(b, 1), ib, h));
        let (x2, y2) = (px(g(c, 0), ic, w), py(g(c, 1), ic, h));
        let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
        if area == 0.0 || !area.is_finite() {
            return;
        }
        let front = (area < 0.0) != self.flip; // counter-clockwise with y up is clockwise here
        if self.side == 0 && !front {
            return;
        }
        if self.side == 1 && front {
            return;
        }
        // only the pixels whose centre can lie inside
        let minx = 0f64.max((x0.min(x1).min(x2) - 0.5).ceil());
        let maxx = ((w as f64) - 1.0).min((x0.max(x1).max(x2) - 0.5).floor());
        let miny = 0f64.max((y0.min(y1).min(y2) - 0.5).ceil());
        let maxy = ((h as f64) - 1.0).min((y0.max(y1).max(y2) - 0.5).floor());
        if minx > maxx || miny > maxy {
            return;
        }
        let (z0, z1, z2) = (g(a, 2) * ia, g(b, 2) * ib, g(c, 2) * ic);
        let inv = 1.0 / area;
        let (e0x, e0y) = ((y1 - y2) * inv, (x2 - x1) * inv);
        let (e1x, e1y) = ((y2 - y0) * inv, (x0 - x2) * inv);
        let (mut r, mut gr, mut bl) = (col[0], col[1], col[2]);
        let (minx, maxx, miny, maxy) = (minx as i64, maxx as i64, miny as i64, maxy as i64);
        for y in miny..=maxy {
            let pyc = y as f64 + 0.5;
            let pxc = minx as f64 + 0.5;
            let mut l0 = e0x * (pxc - x2) + e0y * (pyc - y2);
            let mut l1 = e1x * (pxc - x2) + e1y * (pyc - y2);
            let row = (y as usize) * w;
            let mut seen = false;
            for x in minx..=maxx {
                let l2 = 1.0 - l0 - l1;
                if l0 >= -1e-9 && l1 >= -1e-9 && l2 >= -1e-9 {
                    seen = true;
                    if vc {
                        r = col[0] * (l0 * g(a, 4) + l1 * g(b, 4) + l2 * g(c, 4));
                        gr = col[1] * (l0 * g(a, 5) + l1 * g(b, 5) + l2 * g(c, 5));
                        bl = col[2] * (l0 * g(a, 6) + l1 * g(b, 6) + l2 * g(c, 6));
                    }
                    self.put(row + x as usize, l0 * z0 + l1 * z1 + l2 * z2, r, gr, bl);
                } else if seen {
                    break;
                }
                l0 += e0x;
                l1 += e1x;
            }
        }
    }

    /// How much nearer than a face a line or point counts, so an edge of a face is not swallowed by it: about 1.5 pixels of depth.
    fn bias(&self, cw: f64) -> f64 {
        let p = &self.p;
        if self.ortho {
            p[10].abs() * 3.0 / (p[0].abs() * self.w as f64)
        } else {
            3.0 * p[14].abs() / (cw.abs() * p[0].abs() * self.w as f64)
        }
    }

    fn dot(&mut self, x: f64, y: f64, z: f64, size: f64, r: f64, gr: f64, b: f64) {
        let s = 1f64.max(js_round(size));
        let (x0, y0) = (js_round(x - s / 2.0), js_round(y - s / 2.0));
        if s.is_nan() || x0.is_nan() || y0.is_nan() {
            return;
        }
        let (jlo, jhi) = (0f64.max(y0), (self.h as f64).min(y0 + s));
        let (ilo, ihi) = (0f64.max(x0), (self.w as f64).min(x0 + s));
        let (mut j, w) = (jlo, self.w);
        while j < jhi {
            let mut i = ilo;
            while i < ihi {
                self.put((j as usize) * w + i as usize, z, r, gr, b);
                i += 1.0;
            }
            j += 1.0;
        }
    }

    fn segment(&mut self, a: &[f64], b: &[f64], col: [f64; 3], vc: bool) {
        let (w, h) = (self.w as f64, self.h as f64);
        let (ia, ib) = (1.0 / g(a, 3), 1.0 / g(b, 3));
        let (x0, y0) = (px(g(a, 0), ia, self.w), py(g(a, 1), ia, self.h));
        let (x1, y1) = (px(g(b, 0), ib, self.w), py(g(b, 1), ib, self.h));
        let z0 = g(a, 2) * ia - self.bias(g(a, 3));
        let z1 = g(b, 2) * ib - self.bias(g(b, 3));
        // cut to the picture (a little outside, for wide lines), so a long line costs only what shows
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        let (dx, dy, m) = (x1 - x0, y1 - y0, self.width);
        for (p, q) in [(-dx, x0 + m), (dx, w + m - x0), (-dy, y0 + m), (dy, h + m - y0)] {
            if p == 0.0 {
                if q < 0.0 {
                    return;
                }
                continue;
            }
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return;
                }
                if t > t0 {
                    t0 = t;
                }
            } else {
                if t < t0 {
                    return;
                }
                if t < t1 {
                    t1 = t;
                }
            }
        }
        let len = dx.abs().max(dy.abs()) * (t1 - t0);
        let n = 1f64.max(len.ceil());
        if !n.is_finite() || n > (w + h) * 4.0 {
            return;
        }
        let steps = n as i64;
        for i in 0..=steps {
            let t = t0 + (t1 - t0) * (i as f64 / n);
            let (mut r, mut gr, mut bl) = (col[0], col[1], col[2]);
            if vc {
                r *= g(a, 4) + (g(b, 4) - g(a, 4)) * t;
                gr *= g(a, 5) + (g(b, 5) - g(a, 5)) * t;
                bl *= g(a, 6) + (g(b, 6) - g(a, 6)) * t;
            }
            let width = self.width;
            self.dot(x0 + dx * t, y0 + dy * t, z0 + (z1 - z0) * t, width, r, gr, bl);
        }
    }
}

/// `Math.round`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn lerp(a: &[f64], b: &[f64], t: f64) -> Vert {
    a.iter().enumerate().map(|(i, v)| v + (g(b, i) - v) * t).collect()
}

/// Sutherland–Hodgman: the part of a polygon (or segment) where `f ≥ 0`, and with `rest` also the part below.
fn cut(poly: &[Vert], f: &dyn Fn(&[f64]) -> f64, closed: bool) -> (Vec<Vert>, Vec<Vert>) {
    let (mut inside, mut out) = (Vec::new(), Vec::new());
    let n = poly.len();
    for i in 0..n {
        let Some(a) = poly.get(i) else { break };
        let fa = f(a);
        if fa >= 0.0 {
            inside.push(a.clone())
        } else {
            out.push(a.clone())
        }
        if !closed && i + 1 == n {
            break;
        }
        let Some(b) = poly.get((i + 1) % n) else { break };
        let fb = f(b);
        if (fa >= 0.0) != (fb >= 0.0) {
            let p = lerp(a, b, fa / (fa - fb));
            inside.push(p.clone());
            out.push(p);
        }
    }
    (inside, out)
}

/// `rasterize(job, geometries, buffers, step)`: draw the job into `buffers` (made the job's size when they are another) and call `on_slice(done)` every
/// `step` primitives (`None`: never). → the picture's `(w, h)`; its pixels are `buffers.data`.
pub fn rasterize(
    job: &Job,
    geometries: &HashMap<String, Geometry>,
    buffers: &mut Buffers,
    step: Option<usize>,
    on_slice: &mut dyn FnMut(usize),
) -> (usize, usize) {
    let (w, h) = (job.w, job.h);
    if buffers.w != w || buffers.h != h || buffers.data.is_empty() {
        buffers.w = w;
        buffers.h = h;
        buffers.data = vec![0; w * h * 4];
        buffers.depth = vec![0.0; w * h];
        buffers.stencil = vec![0; w * h];
    }
    let c = [clamp8(job.clear[0]), clamp8(job.clear[1]), clamp8(job.clear[2]), clamp8(job.clear[3])];
    for px4 in buffers.data.as_chunks_mut::<4>().0 {
        *px4 = c;
    }
    buffers.depth.fill(f64::INFINITY);
    buffers.stencil.fill(0);
    let p = job.proj;
    let ortho = p[15] == 1.0;
    let mut done: usize = 0;
    let tick = |done: &mut usize, on_slice: &mut dyn FnMut(usize)| {
        *done += 1;
        if step.is_some_and(|s| s != 0 && done.is_multiple_of(s)) {
            on_slice(*done);
        }
    };
    let Buffers { data, depth, stencil, .. } = buffers;
    let mut r = Raster {
        w,
        h,
        p,
        ortho,
        data,
        depth,
        sten: stencil,
        depth_test: false,
        depth_write: false,
        color_write: false,
        side: 0,
        flip: false,
        width: 1.0,
        alpha: 1.0,
        st: None,
    };
    for it in &job.items {
        if it.clear_stencil_before {
            r.sten.fill(0);
        }
        let Some(gm) = geometries.get(&it.g) else { continue };
        r.depth_test = it.depth_test;
        r.depth_write = it.depth_write;
        r.color_write = it.color_write;
        r.side = it.side;
        r.flip = it.flip;
        r.width = it.width;
        r.st = it.stencil;
        r.alpha = it.opacity;
        let nv = gm.pos.len() / 3;
        let m = &it.mv;
        let planes = &it.planes;
        let k_n = planes.len();
        let mut clip = vec![0.0f64; nv * 4];
        let mut view = vec![0.0f64; nv * 3];
        let mut dist = vec![0.0f64; nv * k_n];
        for i in 0..nv {
            let at = |k: usize| f64::from(gm.pos.get(i * 3 + k).copied().unwrap_or(f32::NAN));
            let (x, y, z) = (at(0), at(1), at(2));
            let vx = m[0] * x + m[4] * y + m[8] * z + m[12];
            let vy = m[1] * x + m[5] * y + m[9] * z + m[13];
            let vz = m[2] * x + m[6] * y + m[10] * z + m[14];
            let put3 = |v: &mut Vec<f64>, o: usize, vals: &[f64]| {
                for (j, x) in vals.iter().enumerate() {
                    if let Some(s) = v.get_mut(o + j) {
                        *s = *x;
                    }
                }
            };
            put3(&mut view, i * 3, &[vx, vy, vz]);
            put3(
                &mut clip,
                i * 4,
                &[
                    p[0] * vx + p[4] * vy + p[8] * vz + p[12],
                    p[1] * vx + p[5] * vy + p[9] * vz + p[13],
                    p[2] * vx + p[6] * vy + p[10] * vz + p[14],
                    p[3] * vx + p[7] * vy + p[11] * vz + p[15],
                ],
            );
            if k_n > 0 {
                let wm = &it.model;
                let wx = wm[0] * x + wm[4] * y + wm[8] * z + wm[12];
                let wy = wm[1] * x + wm[5] * y + wm[9] * z + wm[13];
                let wz = wm[2] * x + wm[6] * y + wm[10] * z + wm[14];
                for (k, pl) in planes.iter().enumerate() {
                    put3(&mut dist, i * k_n + k, &[pl[0] * wx + pl[1] * wy + pl[2] * wz + pl[3]]);
                }
            }
        }
        let vcol = it.vc && gm.color.is_some();
        let colv = |i: usize, k: usize| -> f64 {
            gm.color.as_ref().map_or(1.0, |c| f64::from(c.get(i * 3 + k).copied().unwrap_or(f32::NAN)) / 255.0)
        };
        let vert = |i: usize| -> Vert {
            let c = if vcol { [colv(i, 0), colv(i, 1), colv(i, 2)] } else { [1.0; 3] };
            let mut v = vec![g(&clip, i * 4), g(&clip, i * 4 + 1), g(&clip, i * 4 + 2), g(&clip, i * 4 + 3), c[0], c[1], c[2]];
            for k in 0..k_n {
                v.push(g(&dist, i * k_n + k));
            }
            v
        };
        let near = |v: &[f64]| g(v, 2) + g(v, 3);
        let into = |o: &mut [f64; 7], i: usize| {
            o[0] = g(&clip, i * 4);
            o[1] = g(&clip, i * 4 + 1);
            o[2] = g(&clip, i * 4 + 2);
            o[3] = g(&clip, i * 4 + 3);
            if vcol {
                o[4] = colv(i, 0);
                o[5] = colv(i, 1);
                o[6] = colv(i, 2);
            } else {
                o[4] = 1.0;
                o[5] = 1.0;
                o[6] = 1.0;
            }
        };
        // the pieces of a polygon that the section planes and the near plane leave
        let pieces = |poly: Vec<Vert>, closed: bool| -> Vec<Vec<Vert>> {
            let mut out = vec![poly.clone()];
            if k_n > 0 {
                if it.any {
                    let mut left = poly;
                    out = Vec::new();
                    let mut k = 0;
                    while k < k_n && left.len() > 1 {
                        let (a, b) = cut(&left, &|v: &[f64]| g(v, 7 + k), closed);
                        if a.len() > 1 {
                            out.push(a);
                        }
                        left = b;
                        k += 1;
                    }
                } else {
                    let mut left = poly;
                    let mut k = 0;
                    while k < k_n && left.len() > 1 {
                        left = cut(&left, &|v: &[f64]| g(v, 7 + k), closed).0;
                        k += 1;
                    }
                    out = vec![left];
                }
            }
            out.into_iter().map(|q| if q.len() > 1 { cut(&q, &near, closed).0 } else { q }).collect()
        };
        let total = gm.index.as_ref().map_or(nv, Vec::len);
        let from = total.min(it.start);
        let to = total.min(from + it.count.unwrap_or(total));
        let at = |i: usize| -> usize { gm.index.as_ref().map_or(i, |ix| ix.get(i).map_or(usize::MAX, |v| *v as usize)) };
        let (mut ca, mut cb, mut cc) = ([0.0f64; 7], [0.0f64; 7], [0.0f64; 7]);
        match it.kind {
            Kind::Tri => {
                let mut i = from;
                while i + 2 < to {
                    let (a, b, c) = (at(i), at(i + 1), at(i + 2));
                    i += 3;
                    tick(&mut done, on_slice);
                    // wholly outside the picture: nothing to do
                    let (wa, wb, wc) = (g(&clip, a * 4 + 3), g(&clip, b * 4 + 3), g(&clip, c * 4 + 3));
                    let cx = |q: usize| g(&clip, q * 4);
                    let cy = |q: usize| g(&clip, q * 4 + 1);
                    if (cx(a) > wa && cx(b) > wb && cx(c) > wc)
                        || (cx(a) < -wa && cx(b) < -wb && cx(c) < -wc)
                        || (cy(a) > wa && cy(b) > wb && cy(c) > wc)
                        || (cy(a) < -wa && cy(b) < -wb && cy(c) < -wc)
                    {
                        continue;
                    }
                    let mut col = it.color;
                    if it.lit {
                        // one light from the camera and a little all round: flat, from the triangle's own normal
                        let vw = |q: usize, k: usize| g(&view, q * 3 + k);
                        let (ux, uy, uz) = (vw(b, 0) - vw(a, 0), vw(b, 1) - vw(a, 1), vw(b, 2) - vw(a, 2));
                        let (vx, vy, vz) = (vw(c, 0) - vw(a, 0), vw(c, 1) - vw(a, 1), vw(c, 2) - vw(a, 2));
                        let (nx, ny, nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
                        let (lx, ly, lz) = if ortho { (0.0, 0.0, 1.0) } else { (vw(a, 0), vw(a, 1), vw(a, 2)) };
                        let len = ((nx * nx + ny * ny + nz * nz) * (lx * lx + ly * ly + lz * lz)).sqrt();
                        // `len ? ... : 1`: zero and NaN take the 1
                        let k = 0.42 + 0.58 * if len != 0.0 && !len.is_nan() { (nx * lx + ny * ly + nz * lz).abs() / len } else { 1.0 };
                        col = [col[0] * k, col[1] * k, col[2] * k];
                    }
                    if k_n == 0 && g(&clip, a * 4 + 2) >= -wa && g(&clip, b * 4 + 2) >= -wb && g(&clip, c * 4 + 2) >= -wc {
                        into(&mut ca, a);
                        into(&mut cb, b);
                        into(&mut cc, c);
                        r.triangle(&ca, &cb, &cc, col, vcol);
                        continue;
                    }
                    for pc in pieces(vec![vert(a), vert(b), vert(c)], true) {
                        for j in 2..pc.len() {
                            if let (Some(p0), Some(p1), Some(p2)) = (pc.first(), pc.get(j - 1), pc.get(j)) {
                                r.triangle(p0, p1, p2, col, vcol);
                            }
                        }
                    }
                }
            }
            Kind::Line => {
                let soup = it.mode != Mode::Strip && it.mode != Mode::Loop;
                let last = if it.mode == Mode::Loop { to } else { to.saturating_sub(1) };
                let mut i = from;
                while i < last {
                    tick(&mut done, on_slice);
                    let nxt = if i + 1 < to { i + 1 } else { from };
                    let pcs = pieces(vec![vert(at(i)), vert(at(nxt))], false);
                    for s in pcs {
                        for j in 1..s.len() {
                            if let (Some(p0), Some(p1)) = (s.get(j - 1), s.get(j)) {
                                r.segment(p0, p1, it.color, vcol);
                            }
                        }
                    }
                    i += if soup { 2 } else { 1 };
                }
            }
            Kind::Point => {
                for i in from..to {
                    tick(&mut done, on_slice);
                    let v = vert(at(i));
                    if near(&v) < 0.0 || g(&v, 3) <= 0.0 {
                        continue;
                    }
                    let ds = v.get(7..).unwrap_or(&[]);
                    if k_n > 0 && !(if it.any { ds.iter().any(|d| *d >= 0.0) } else { ds.iter().all(|d| *d >= 0.0) }) {
                        continue;
                    }
                    let iw = 1.0 / g(&v, 3);
                    let bias = r.bias(g(&v, 3));
                    let (sx, sy) = (px(g(&v, 0), iw, w), py(g(&v, 1), iw, h));
                    r.dot(sx, sy, g(&v, 2) * iw - bias, it.width, it.color[0] * g(&v, 4), it.color[1] * g(&v, 5), it.color[2] * g(&v, 6));
                }
            }
        }
        if it.clear_stencil {
            r.sten.fill(0);
        }
    }
    (w, h)
}

/// `rasterizeNow(job, geometries, buffers)`: the whole job at once.
pub fn rasterize_now(job: &Job, geometries: &HashMap<String, Geometry>, buffers: &mut Buffers) -> (usize, usize) {
    rasterize(job, geometries, buffers, None, &mut |_| {})
}
