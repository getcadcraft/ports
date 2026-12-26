//! picture-solid.js (0.13 MW.95) — Picture to print: a grey picture becomes one closed solid whose thickness follows
//! the picture (a lithophane or a raised relief), flat or bent round a vertical axis. Lengths in millimetres. The grid
//! and its thickness are 32-bit floats as in the JS (`Float32Array`).

use crate::js::{round, to_fixed};
use crate::vec::P3;
use std::collections::HashMap;

pub type Tri = [P3; 3];
pub const MAX_TRIS: usize = 100_000;
pub const MIN_CELL: f64 = 0.1;
pub const MIN_THIN: f64 = 0.4;
pub const GROUP_MAX_TRIS: usize = 8000;

/// A refusal: the code the dialog keys on and the developer text.
#[derive(Clone, Debug, PartialEq)]
pub struct PicErr {
    pub code: &'static str,
    pub msg: String,
}
fn refuse(code: &'static str, msg: impl Into<String>) -> PicErr {
    PicErr { code, msg: msg.into() }
}

/// The most columns a picture of aspect h/w may have so the solid stays within MAX_TRIS.
pub fn max_cols(aspect: f64, shape: &str, frame: bool, foot: bool) -> f64 {
    let _ = frame;
    let mut best = 2.0;
    for c in 2..=400 {
        let c = f64::from(c);
        let r = f64::max(2.0, round((c - 1.0) * aspect) + 1.0);
        let top = 2.0 * (c - 1.0) * (r - 1.0);
        let border = 2.0 * (c - 1.0 + r - 1.0);
        let total = if shape == "curved" { 2.0 * top + 2.0 * border } else { top + border * 2.0 + if foot { 40.0 } else { 0.0 } };
        if total <= MAX_TRIS as f64 * 0.97 {
            best = c;
        } else {
            break;
        }
    }
    best
}

/// `boxBlur`: a separable box blur of `rad` cells on a grid of 32-bit floats.
pub fn box_blur(a: &[f32], cols: usize, rows: usize, rad: i64) -> Vec<f32> {
    if rad <= 0 {
        return a.to_vec();
    }
    let mut tmp = vec![0f32; a.len()];
    let mut out = vec![0f32; a.len()];
    for j in 0..rows {
        for i in 0..cols {
            let (mut s, mut n) = (0.0f64, 0.0f64);
            for k in -rad..=rad {
                let x = i as i64 + k;
                if x >= 0 && (x as usize) < cols {
                    s += f64::from(a[j * cols + x as usize]);
                    n += 1.0;
                }
            }
            tmp[j * cols + i] = (s / n) as f32;
        }
    }
    for j in 0..rows {
        for i in 0..cols {
            let (mut s, mut n) = (0.0f64, 0.0f64);
            for k in -rad..=rad {
                let y = j as i64 + k;
                if y >= 0 && (y as usize) < rows {
                    s += f64::from(tmp[y as usize * cols + i]);
                    n += 1.0;
                }
            }
            out[j * cols + i] = (s / n) as f32;
        }
    }
    out
}

/// For `n` output points over `src` source pixels: per point the (pixel, weight) list of the pixels under its cell.
fn spans(n: usize, src: usize) -> Vec<Vec<(usize, f64)>> {
    let srcf = src as f64;
    let step = if n > 1 { (srcf - 1.0) / (n as f64 - 1.0) } else { srcf };
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let c = if n > 1 { 0.5 + k as f64 * step } else { srcf / 2.0 };
        let lo = f64::max(0.0, c - step / 2.0);
        let hi = f64::min(srcf, c + step / 2.0);
        let mut list: Vec<(usize, f64)> = Vec::new();
        let mut tot = 0.0;
        let mut p = lo.floor();
        while p < hi.ceil() && p < srcf {
            let wgt = f64::min(hi, p + 1.0) - f64::max(lo, p);
            if wgt > 1e-12 {
                list.push((p as usize, wgt));
                tot += wgt;
            }
            p += 1.0;
        }
        if list.is_empty() {
            let p = f64::min(srcf - 1.0, f64::max(0.0, c.floor()));
            list.push((p as usize, 1.0));
            tot = 1.0;
        }
        out.push(list.into_iter().map(|(p, w)| (p, w / tot)).collect());
    }
    out
}

/// The grid of a picture: thickness fractions 0…1 (32-bit), rows top-down.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub cols: usize,
    pub rows: usize,
    pub t: Vec<f32>,
    pub src_w: usize,
    pub src_h: usize,
}

/// The options of `pictureGrid`.
#[derive(Clone, Debug)]
pub struct GridOpts {
    pub cols: f64,
    pub smooth: f64,
    pub deep: String,
    pub gamma: f64,
}
impl Default for GridOpts {
    fn default() -> Self {
        Self { cols: 100.0, smooth: 0.0, deep: "dark".into(), gamma: 1.0 }
    }
}

/// `pictureGrid(values, w, h, opts)`: resampled by area average, blurred 0…3 cells, deep = dark or light.
pub fn picture_grid(values: &[f64], w: usize, h: usize, o: &GridOpts) -> Result<Grid, PicErr> {
    if !(w >= 1 && h >= 1) || values.len() < w * h {
        return Err(refuse("grid", "the picture has no pixels"));
    }
    let cols = f64::max(2.0, f64::min(round(o.cols), w as f64)) as usize;
    let rows = f64::max(2.0, f64::min(round((cols as f64 - 1.0) * h as f64 / w as f64) + 1.0, h as f64)) as usize;
    let (sx, sy) = (spans(cols, w), spans(rows, h));
    let mut mid = vec![0f32; cols * h];
    for y in 0..h {
        for i in 0..cols {
            let mut s = 0.0;
            for (p, wgt) in &sx[i] {
                s += values[y * w + p] * wgt;
            }
            mid[y * cols + i] = s as f32;
        }
    }
    let mut t = vec![0f32; cols * rows];
    for j in 0..rows {
        for i in 0..cols {
            let mut s = 0.0;
            for (p, wgt) in &sy[j] {
                s += f64::from(mid[p * cols + i]) * wgt;
            }
            t[j * cols + i] = s as f32;
        }
    }
    let rad = f64::max(0.0, f64::min(3.0, round(o.smooth))) as i64;
    let mut t = box_blur(&t, cols, rows, rad);
    let g = if o.gamma > 0.0 { o.gamma } else { 1.0 };
    for x in t.iter_mut() {
        let mut v = f64::min(1.0, f64::max(0.0, f64::from(*x)));
        if o.deep == "dark" {
            v = 1.0 - v;
        }
        *x = (if g == 1.0 { v } else { v.powf(g) }) as f32;
    }
    Ok(Grid { cols, rows, t, src_w: w, src_h: h })
}

fn volume(tris: &[Tri]) -> f64 {
    let mut v = 0.0;
    for [a, b, c] in tris {
        v += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
    }
    v
}

/// `boxTris(x0, y0, z0, x1, y1, z1)`: twelve triangles of a box.
pub fn box_tris(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Vec<Tri> {
    let v = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    let q = |a: usize, b: usize, c: usize, d: usize| [[v[a], v[b], v[c]], [v[a], v[c], v[d]]];
    [q(0, 3, 2, 1), q(4, 5, 6, 7), q(0, 1, 5, 4), q(1, 2, 6, 5), q(2, 3, 7, 6), q(3, 0, 4, 7)].concat()
}

/// A frame set in the grid points.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub width: f64,
    pub thickness: f64,
}
/// The foot of a flat plate (needs a union of triangle lists).
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub depth: f64,
    pub length: f64,
}
/// The options of `pictureSolid`.
#[derive(Clone, Debug)]
pub struct SolidOpts {
    pub width: f64,
    pub t_min: f64,
    pub t_max: f64,
    pub shape: String,
    pub angle: Option<f64>,
    pub frame: Option<Frame>,
    pub foot: Option<Foot>,
}
/// What `pictureSolid` gives besides the triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub triangles: usize,
    pub cell: f64,
    pub cols: usize,
    pub rows: usize,
}
/// A union of triangle lists (booleanTris in print-solid.js).
pub type Union<'a> = &'a dyn Fn(&[Vec<Tri>]) -> Vec<Tri>;

fn fixed(x: f64, f: usize) -> String {
    crate::js::num_str(to_fixed(x, f).parse::<f64>().unwrap_or(f64::NAN))
}

/// `pictureSolid(grid, opts)`: (triangles with outward normals, triangles of the skin alone, stats).
pub fn picture_solid(grid: &Grid, o: &SolidOpts, union: Option<Union<'_>>) -> Result<(Vec<Tri>, usize, Stats), PicErr> {
    let angle = o.angle.unwrap_or(180.0);
    let (cols, rows) = (grid.cols, grid.rows);
    let (width, t_min, t_max) = (o.width, o.t_min, o.t_max);
    if !(cols >= 2 && rows >= 2) || grid.t.len() != cols * rows {
        return Err(refuse("grid", "the grid is not a picture"));
    }
    if !(t_min >= MIN_THIN) {
        return Err(refuse("tmin", "the thinnest part must be at least 0.4 mm"));
    }
    if !(t_max > t_min) {
        return Err(refuse("trange", "the thickest part must be more than the thinnest"));
    }
    let cell = width / (cols as f64 - 1.0);
    if !(cell >= MIN_CELL) {
        return Err(refuse("cell", format!("the cells would be {} mm, under 0.1 mm", fixed(cell, 3))));
    }
    let curved = o.shape == "curved";
    if curved && !(30.0 <= angle && angle <= 360.0) {
        return Err(refuse("angle", "the angle must be from 30 to 360 degrees"));
    }
    let r_in = if curved { width / (angle * std::f64::consts::PI / 180.0) } else { 0.0 };
    if curved && !(r_in > t_max) {
        return Err(refuse(
            "tight",
            format!("the curve is too tight: the inside radius {} mm is not above the thickest part", fixed(r_in, 2)),
        ));
    }
    if let Some(f) = &o.frame {
        if !(f.width > 0.0) || !(f.thickness >= t_min) || f.width * 2.0 >= width {
            return Err(refuse("frame", "the frame must be narrower than half the picture and at least as thick as the thinnest part"));
        }
        if curved && f.thickness >= r_in {
            return Err(refuse("tight", "the frame is thicker than the curve allows"));
        }
    }
    if let (Some(ft), false) = (&o.foot, curved) {
        let floor = f64::max(t_max, o.frame.map_or(0.0, |f| f.thickness));
        if !(ft.depth > floor) || !(ft.length > 0.0) {
            return Err(refuse("foot", "the foot must be deeper than the plate"));
        }
    }
    let height = (rows as f64 - 1.0) * cell;
    let mut th = vec![0f32; cols * rows];
    for j in 0..rows {
        for i in 0..cols {
            let mut d = t_min + f64::from(grid.t[j * cols + i]) * (t_max - t_min);
            if let Some(f) = &o.frame {
                let (x, y, e) = (i as f64 * cell, j as f64 * cell, 1e-9);
                if x < f.width - e || x > width - f.width + e || y < f.width - e || y > height - f.width + e {
                    d = f.thickness;
                }
            }
            th[j * cols + i] = d as f32;
        }
    }
    let full = curved && angle >= 360.0 - 1e-9;
    let mut v: Vec<P3> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let mut outer = vec![0usize; cols * rows];
    let mut inner: Vec<Option<usize>> = vec![None; cols * rows];
    let mut inner_pts: Vec<P3> = vec![[0.0; 3]; cols * rows];
    for j in 0..rows {
        for i in 0..cols {
            let k = j * cols + i;
            if full && i == cols - 1 {
                outer[k] = outer[j * cols];
                continue;
            }
            let d = f64::from(th[k]);
            let (x, y) = (i as f64 * cell, (rows - 1 - j) as f64 * cell);
            let (po, pi) = if !curved {
                ([x, y, d], [x, y, 0.0])
            } else {
                use crate::jsmath::JsMath;
                let a = (i as f64 * angle / (cols as f64 - 1.0)) * std::f64::consts::PI / 180.0;
                let (c, s, ro) = (a.jcos(), a.jsin(), r_in + d);
                ([ro * c, ro * s, y], [r_in * c, r_in * s, y])
            };
            outer[k] = v.len();
            v.push(po);
            inner_pts[k] = pi;
        }
    }
    let mut inner_id = |k: usize, v: &mut Vec<P3>| -> usize {
        if inner[k].is_none() {
            let (j, i) = (k / cols, k % cols);
            let base = if full && i == cols - 1 { j * cols } else { k };
            if inner[base].is_none() {
                inner[base] = Some(v.len());
                v.push(inner_pts[base]);
            }
            inner[k] = inner[base];
        }
        inner[k].unwrap_or(0)
    };
    let push = |tris: &mut Vec<[usize; 3]>, a: usize, b: usize, c: usize| {
        if a != b && b != c && a != c {
            tris.push([a, b, c]);
        }
    };
    for j in 0..rows - 1 {
        for i in 0..cols - 1 {
            let (a, b, c, d) = (outer[j * cols + i], outer[j * cols + i + 1], outer[(j + 1) * cols + i], outer[(j + 1) * cols + i + 1]);
            push(&mut tris, a, c, d);
            push(&mut tris, a, d, b);
        }
    }
    let skin = tris.len();
    let mut seen: HashMap<(usize, usize), ()> = HashMap::new();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for [a, b, c] in &tris {
        for (p, q) in [(*a, *b), (*b, *c), (*c, *a)] {
            if seen.insert((p, q), ()).is_none() {
                edges.push((p, q));
            }
        }
    }
    let border: Vec<(usize, usize)> = edges.iter().filter(|(p, q)| !seen.contains_key(&(*q, *p))).copied().collect();
    let mut mate: HashMap<usize, usize> = HashMap::new();
    for (k, o) in outer.iter().enumerate() {
        mate.insert(*o, k);
    }
    if curved {
        for j in 0..rows - 1 {
            for i in 0..cols - 1 {
                let a = inner_id(j * cols + i, &mut v);
                let b = inner_id(j * cols + i + 1, &mut v);
                let c = inner_id((j + 1) * cols + i, &mut v);
                let d = inner_id((j + 1) * cols + i + 1, &mut v);
                push(&mut tris, a, d, c);
                push(&mut tris, a, b, d);
            }
        }
    } else if let Some(&(first, _)) = border.first() {
        let next: HashMap<usize, usize> = border.iter().copied().collect();
        let (mut cx, mut cy) = (0.0, 0.0);
        for (p, _) in &border {
            cx += v[*p][0];
            cy += v[*p][1];
        }
        let n = border.len() as f64;
        let mid = v.len();
        v.push([cx / n, cy / n, 0.0]);
        let mut p = first;
        loop {
            let Some(&q) = next.get(&p) else { break };
            let (mq, mp) = (inner_id(mate.get(&q).copied().unwrap_or(0), &mut v), inner_id(mate.get(&p).copied().unwrap_or(0), &mut v));
            push(&mut tris, mid, mq, mp);
            p = q;
            if p == first || !next.contains_key(&p) {
                break;
            }
        }
    }
    for (p, q) in &border {
        let ip = inner_id(mate.get(p).copied().unwrap_or(0), &mut v);
        let iq = inner_id(mate.get(q).copied().unwrap_or(0), &mut v);
        push(&mut tris, *q, *p, ip);
        push(&mut tris, *q, ip, iq);
    }
    let mut out: Vec<Tri> = tris.iter().map(|[a, b, c]| [v[*a], v[*b], v[*c]]).collect();
    if volume(&out) < 0.0 {
        out = out.into_iter().map(|[a, b, c]| [a, c, b]).collect();
    }
    if let (Some(ft), false) = (&o.foot, curved) {
        let Some(u) = union else { return Err(refuse("foot", "the foot needs the solid library")) };
        out = u(&[out, box_tris(0.0, 0.0, 0.0, width, ft.length, ft.depth)]);
    }
    if out.len() > MAX_TRIS {
        return Err(refuse("size", format!("this grid makes {} triangles, more than {MAX_TRIS} allowed", out.len())));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for t in &out {
        for p in t {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let (w, h, d) = if curved { (ext[0], ext[2], ext[1]) } else { (ext[0], ext[1], ext[2]) };
    let stats = Stats { width: w, height: h, depth: d, triangles: out.len(), cell, cols, rows };
    Ok((out, skin, stats))
}
