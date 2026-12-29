//! raster/image.js (0.17.0) — scan clean-up for scanned drawings: grey, threshold to black and white, despeckle, deskew, crop,
//! paint and erase. Plain byte arrays, classic image processing only. The connected-piece labelling lives in
//! [`crate::raster_util::label`].
//!
//! A grey picture is a [`Bitmap`] holding 0 black … 255 paper; a bitmap is a [`Bitmap`] with 1 = ink, 0 = paper. Pixel (x, y)
//! has its top-left corner at (x, y) and its centre at (x + .5, y + .5); y runs down. A colour or grey picture with a channel
//! count is an [`Image`]. The arithmetic is the JS's, in `f64`, in the same order; `Math.round` is `floor(x + .5)`.

use crate::raster_util::{Bitmap, RasterError, check_size, label, refuse};

/// A picture `{ w, h, channels, data, x0?, y0? }`: `data` has `w · h · channels` bytes; `x0`, `y0` are what [`crop`] adds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub channels: usize,
    pub data: Vec<u8>,
    pub x0: usize,
    pub y0: usize,
}

fn at(v: &[u8], i: usize) -> u8 {
    v.get(i).copied().unwrap_or(0)
}
fn put(v: &mut [u8], i: usize, x: u8) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}
fn atf(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.0)
}
/// `Math.round`.
fn jround(x: f64) -> f64 {
    (x + 0.5).floor()
}
/// The JS `x >> 1` for a window size (int32 shift).
fn half(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let i = (x.trunc() % 4294967296.0) as i64 as i32;
    f64::from(i >> 1)
}

/// `toGrey(img)`: grey from a picture (1 channel: as is; otherwise the first three of every three bytes, weights 77/151/28).
pub fn to_grey(img: &Image) -> Bitmap {
    if img.channels == 1 {
        return Bitmap { w: img.w, h: img.h, data: img.data.clone() };
    }
    let mut g = vec![0u8; img.w * img.h];
    for (i, o) in (0..g.len()).zip((0..).step_by(3)) {
        let (a, b, c) = (img.data.get(o), img.data.get(o + 1), img.data.get(o + 2));
        // a missing byte is `undefined`: NaN, and NaN >> 8 is 0
        if let (Some(a), Some(b), Some(c)) = (a, b, c) {
            put(&mut g, i, ((u32::from(*a) * 77 + u32::from(*b) * 151 + u32::from(*c) * 28) >> 8) as u8);
        }
    }
    Bitmap { w: img.w, h: img.h, data: g }
}

/// `otsu(grey)`: the level 0–255 (ink = value <= level).
pub fn otsu(grey: &Bitmap) -> u8 {
    let mut hist = [0f64; 256];
    for &v in &grey.data {
        if let Some(c) = hist.get_mut(usize::from(v)) {
            *c += 1.0;
        }
    }
    let total = grey.data.len() as f64;
    let mut sum = 0.0;
    for (t, hv) in hist.iter().enumerate() {
        sum += t as f64 * hv;
    }
    let (mut w_b, mut sum_b, mut best, mut level) = (0.0f64, 0.0f64, 0.0f64, 127u8);
    for (t, hv) in hist.iter().enumerate() {
        w_b += hv;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += t as f64 * hv;
        let m_b = sum_b / w_b;
        let m_f = (sum - sum_b) / w_f;
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            level = t as u8;
        }
    }
    level
}

/// Integral images of the grey values (and their squares when `sq`): `(w + 1) · (h + 1)` cells.
fn integral(grey: &Bitmap, sq: bool) -> (Vec<f64>, Vec<f64>) {
    let (w, h) = (grey.w, grey.h);
    let w1 = w + 1;
    let mut i1 = vec![0f64; w1 * (h + 1)];
    let mut i2 = vec![0f64; if sq { w1 * (h + 1) } else { 0 }];
    for y in 0..h {
        let (mut s, mut s2) = (0.0f64, 0.0f64);
        for x in 0..w {
            let v = f64::from(at(&grey.data, y * w + x));
            s += v;
            s2 += v * v;
            let up = atf(&i1, y * w1 + x + 1);
            put_f(&mut i1, (y + 1) * w1 + x + 1, up + s);
            if sq {
                let up2 = atf(&i2, y * w1 + x + 1);
                put_f(&mut i2, (y + 1) * w1 + x + 1, up2 + s2);
            }
        }
    }
    (i1, i2)
}
fn put_f(v: &mut [f64], i: usize, x: f64) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}
/// The sum over the box [x0, x1) × [y0, y1) from an integral image.
fn box_sum(i: &[f64], w1: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> f64 {
    atf(i, y1 * w1 + x1) - atf(i, y0 * w1 + x1) - atf(i, y1 * w1 + x0) + atf(i, y0 * w1 + x0)
}

/// `flatten(grey, { window })`: the paper evened out (each pixel over the local mean of a large window; paper ≈ 235). `window`
/// 0 = about 1/10 of the short side.
pub fn flatten(grey: &Bitmap, window: f64) -> Result<Bitmap, RasterError> {
    let (w, h) = (grey.w, grey.h);
    check_size(w as f64, h as f64, 1.0)?;
    let win = if window > 0.0 { window } else { jround(w.min(h) as f64 / 10.0) };
    let r = half(win).max(15.0) as usize;
    let w1 = w + 1;
    let (ii, _) = integral(grey, false);
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(r);
        let y1 = h.min(y + r + 1);
        for x in 0..w {
            let x0 = x.saturating_sub(r);
            let x1 = w.min(x + r + 1);
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            let mean = box_sum(&ii, w1, x0, y0, x1, y1) / n;
            let v = f64::from(at(&grey.data, y * w + x)) * 235.0 / mean.max(40.0);
            put(&mut out, y * w + x, if v > 255.0 { 255 } else { v as u8 });
        }
    }
    Ok(Bitmap { w, h, data: out })
}

/// How [`threshold`] decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThresholdMode {
    /// Flatten, then Otsu (the default).
    Auto,
    /// Sauvola, local.
    Adaptive,
    /// One Otsu level for the whole sheet.
    Otsu,
    /// A fixed level.
    Level,
}

/// The options of [`threshold`] (`{ mode = 'auto', level = 128, window = 0, k = 0.2 }`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThresholdOpts {
    pub mode: ThresholdMode,
    pub level: f64,
    pub window: f64,
    pub k: f64,
}
impl Default for ThresholdOpts {
    fn default() -> Self {
        ThresholdOpts { mode: ThresholdMode::Auto, level: 128.0, window: 0.0, k: 0.2 }
    }
}

fn ink_where(grey: &Bitmap, t: f64) -> Bitmap {
    Bitmap { w: grey.w, h: grey.h, data: grey.data.iter().map(|&v| u8::from(f64::from(v) <= t)).collect() }
}

/// `threshold(grey, opts)`: black and white from grey (1 = ink).
pub fn threshold(grey: &Bitmap, o: &ThresholdOpts) -> Result<Bitmap, RasterError> {
    let (w, h) = (grey.w, grey.h);
    check_size(w as f64, h as f64, 1.0)?;
    match o.mode {
        ThresholdMode::Level => return Ok(ink_where(grey, o.level)),
        ThresholdMode::Auto => {
            let f = flatten(grey, o.window)?;
            let t = otsu(&f);
            return Ok(ink_where(&f, f64::from(t)));
        }
        ThresholdMode::Otsu => return Ok(ink_where(grey, f64::from(otsu(grey)))),
        ThresholdMode::Adaptive => {}
    }
    let win = if o.window > 0.0 { o.window } else { jround(w.min(h) as f64 / 16.0) };
    let r = half(win).max(7.0) as usize;
    let w1 = w + 1;
    let (ii, ii2) = integral(grey, true);
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(r);
        let y1 = h.min(y + r + 1);
        for x in 0..w {
            let x0 = x.saturating_sub(r);
            let x1 = w.min(x + r + 1);
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            let sum = box_sum(&ii, w1, x0, y0, x1, y1);
            let sum2 = box_sum(&ii2, w1, x0, y0, x1, y1);
            let mean = sum / n;
            let sd = (sum2 / n - mean * mean).max(0.0).sqrt();
            let t = mean * (1.0 + o.k * (sd / 128.0 - 1.0));
            put(&mut out, y * w + x, u8::from(f64::from(at(&grey.data, y * w + x)) <= t));
        }
    }
    Ok(Bitmap { w, h, data: out })
}

/// `bitmapToGrey(bm)`: ink 0, paper 255.
pub fn bitmap_to_grey(bm: &Bitmap) -> Bitmap {
    let mut g = vec![0u8; bm.w * bm.h];
    for (i, c) in g.iter_mut().enumerate() {
        *c = if at(&bm.data, i) != 0 { 0 } else { 255 };
    }
    Bitmap { w: bm.w, h: bm.h, data: g }
}

/// `greyToBitmap(grey, level = 128)`: ink where the grey is at most `level`.
pub fn grey_to_bitmap(grey: &Bitmap, level: f64) -> Bitmap {
    let mut b = vec![0u8; grey.w * grey.h];
    for (i, c) in b.iter_mut().enumerate() {
        *c = u8::from(f64::from(at(&grey.data, i)) <= level);
    }
    Bitmap { w: grey.w, h: grey.h, data: b }
}

/// `despeckle(bm, { maxArea = 6 })`: in place, the ink pieces of at most `max_area` pixels (8-connected) go. → (removed, kept).
pub fn despeckle(bm: &mut Bitmap, max_area: f64) -> (usize, usize) {
    let lb = label(bm);
    let mut drop = vec![false; lb.count + 1];
    let (mut removed, mut kept) = (0usize, 0usize);
    for c in 0..lb.count {
        if f64::from(lb.piece(c)[0]) <= max_area {
            if let Some(d) = drop.get_mut(c + 1) {
                *d = true;
            }
            removed += 1;
        } else {
            kept += 1;
        }
    }
    if removed > 0 {
        for i in 0..bm.data.len() {
            let l = lb.lab.get(i).copied().unwrap_or(0);
            if l != 0 && drop.get(l as usize).copied().unwrap_or(false) {
                put(&mut bm.data, i, 0);
            }
        }
    }
    (removed, kept)
}

/// What [`find_skew`] finds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Skew {
    pub deg: f64,
    pub confidence: f64,
    pub points: usize,
}

/// `findSkew(bm, { maxDeg = 10 })`: the angle the sheet's long lines lie at (anticlockwise on screen, + = lines rise to the
/// right); rotating by −deg squares them. A coarse pass (0.25°) over ±maxDeg, then 0.02° around the best.
pub fn find_skew(bm: &Bitmap, max_deg: f64) -> Skew {
    let (w, h) = (bm.w, bm.h);
    let ink: usize = bm.data.iter().map(|&v| usize::from(v)).sum();
    if ink < 50 {
        return Skew { deg: 0.0, confidence: 0.0, points: ink };
    }
    let step = ((ink as f64 / 150000.0).ceil() as usize).max(1);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let (mut px, mut py) = (Vec::new(), Vec::new());
    let mut seen = 0usize;
    for y in 0..h {
        for x in 0..w {
            if at(&bm.data, y * w + x) != 0 {
                let take = seen.is_multiple_of(step);
                seen += 1;
                if take {
                    px.push(x as f64 - cx);
                    py.push(cy - y as f64);
                }
            }
        }
    }
    let n = px.len();
    let diag = ((w as f64).hypot(h as f64)).ceil() + 4.0;
    let len = (2.0 * diag + 2.0) as usize;
    let mut hist = vec![0f64; len];
    let mut hist2 = vec![0f64; len];
    let mut score = |deg: f64| -> f64 {
        let a = deg * std::f64::consts::PI / 180.0;
        let (c, s) = (a.cos(), a.sin());
        hist.fill(0.0);
        hist2.fill(0.0);
        for i in 0..n {
            let (x, y) = (atf(&px, i), atf(&py, i));
            let xr = x * c + y * s;
            let yr = -x * s + y * c;
            // typed-array indices outside the array are ignored
            let bump = |v: &mut [f64], t: f64| {
                let k = t.trunc();
                if k >= 0.0
                    && let Some(cell) = v.get_mut(k as usize)
                {
                    *cell += 1.0;
                }
            };
            bump(&mut hist, yr + diag);
            bump(&mut hist2, xr + diag);
        }
        let mut sc = 0.0;
        for i in 0..len {
            sc += atf(&hist, i) * atf(&hist, i) + atf(&hist2, i) * atf(&hist2, i);
        }
        sc
    };
    let mut trial: Vec<f64> = Vec::new();
    let (mut best, mut best_s) = (0.0f64, -1.0f64);
    let mut d = -max_deg;
    while d <= max_deg + 1e-9 {
        let s = score(d);
        trial.push(s);
        if s > best_s {
            best_s = s;
            best = d;
        }
        d += 0.25;
    }
    let fine0 = best;
    let mut d = fine0 - 0.25;
    while d <= fine0 + 0.25 + 1e-9 {
        let s = score(d);
        if s > best_s {
            best_s = s;
            best = d;
        }
        d += 0.02;
    }
    trial.sort_by(|p, q| p.total_cmp(q));
    let med = trial.get(trial.len() >> 1).copied().filter(|m| *m != 0.0).unwrap_or(1.0);
    Skew { deg: jround(best * 100.0) / 100.0, confidence: best_s / med, points: n }
}

/// `rotateGrey(grey, deg, { fill = 255 })`: the picture turned `deg` anticlockwise on screen about its middle (bilinear, same
/// size).
pub fn rotate_grey(grey: &Bitmap, deg: f64, fill: u8) -> Result<Bitmap, RasterError> {
    let (w, h) = (grey.w, grey.h);
    check_size(w as f64, h as f64, 1.0)?;
    let mut out = vec![0u8; w * h];
    let a = deg * std::f64::consts::PI / 180.0;
    let (c, s) = (a.cos(), a.sin());
    let (cx, cy) = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
    let g = |xx: f64, yy: f64| -> f64 {
        let yy = yy.min(h as f64 - 1.0).max(0.0) as usize;
        let xx = xx.min(w as f64 - 1.0).max(0.0) as usize;
        f64::from(at(&grey.data, yy * w + xx))
    };
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            let sx = cx + dx * c - dy * s;
            let sy = cy + dx * s + dy * c;
            let o = y * w + x;
            if sx < -0.5 || sy < -0.5 || sx > w as f64 - 0.5 || sy > h as f64 - 0.5 {
                put(&mut out, o, fill);
                continue;
            }
            let (x0, y0) = (sx.floor(), sy.floor());
            let (fx, fy) = (sx - x0, sy - y0);
            let v = (g(x0, y0) * (1.0 - fx) + g(x0 + 1.0, y0) * fx) * (1.0 - fy)
                + (g(x0, y0 + 1.0) * (1.0 - fx) + g(x0 + 1.0, y0 + 1.0) * fx) * fy;
            put(&mut out, o, jround(v) as u8);
        }
    }
    Ok(Bitmap { w, h, data: out })
}

/// `rotateBitmap(bm, deg)`: rotated as grey, then cut at half (127).
pub fn rotate_bitmap(bm: &Bitmap, deg: f64) -> Result<Bitmap, RasterError> {
    let g = rotate_grey(&bitmap_to_grey(bm), deg, 255)?;
    Ok(grey_to_bitmap(&g, 127.0))
}

/// `crop(img, x0, y0, x1, y1)`: the pixels [x0, x1) × [y0, y1) as a new picture (`x0`, `y0` of the result are the corner).
pub fn crop(img: &Image, x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Image, RasterError> {
    let x0 = x0.floor().max(0.0);
    let y0 = y0.floor().max(0.0);
    let x1 = x1.ceil().min(img.w as f64);
    let y1 = y1.ceil().min(img.h as f64);
    if x1 <= x0 || y1 <= y0 || x0.is_nan() || y0.is_nan() || x1.is_nan() || y1.is_nan() {
        return refuse("empty", "");
    }
    let ch = if img.channels == 0 { 1 } else { img.channels };
    let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = vec![0u8; w * h * ch];
    for y in 0..h {
        let a = ((y + y0) * img.w + x0) * ch;
        let b = ((y + y0) * img.w + x1) * ch;
        let src = img.data.get(a.min(img.data.len())..b.min(img.data.len())).unwrap_or(&[]);
        if let Some(dst) = out.get_mut(y * w * ch..y * w * ch + src.len()) {
            dst.copy_from_slice(src);
        }
    }
    Ok(Image { w, h, channels: img.channels, data: out, x0, y0 })
}

/// The JS `Uint8Array` store of a number: truncate, wrap modulo 256; not a finite number is 0.
fn to_u8(v: f64) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.trunc().rem_euclid(256.0)) as u8
}

/// The x runs of a polygon's even-odd fill on the row `y` (the pixel centres between pairs of crossings): (first, last) pixel.
fn runs(p: &[(f64, f64)], y: usize, w: usize) -> Vec<(usize, usize)> {
    let yc = y as f64 + 0.5;
    let mut xs: Vec<f64> = Vec::new();
    let mut j = p.len().saturating_sub(1);
    for i in 0..p.len() {
        let (a, b) = (p.get(j).copied().unwrap_or((0.0, 0.0)), p.get(i).copied().unwrap_or((0.0, 0.0)));
        if (a.1 <= yc) != (b.1 <= yc) {
            xs.push(a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0));
        }
        j = i;
    }
    xs.sort_by(|p, q| p.total_cmp(q));
    let mut out = Vec::new();
    let mut k = 0;
    while k + 1 < xs.len() {
        let x0 = (atf(&xs, k) - 0.5).ceil().max(0.0);
        let x1 = (atf(&xs, k + 1) - 0.5).floor().min(w as f64 - 1.0);
        if x0 <= x1 {
            out.push((x0 as usize, x1 as usize));
        }
        k += 2;
    }
    out
}
/// The rows of a polygon inside a picture of height `h`: (first, last), or none.
fn rows(p: &[(f64, f64)], h: usize) -> Option<(usize, usize)> {
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for q in p {
        ymin = ymin.min(q.1);
        ymax = ymax.max(q.1);
    }
    let ay = ymin.floor().max(0.0);
    let by = ymax.ceil().min(h as f64 - 1.0);
    if ay <= by { Some((ay as usize, by as usize)) } else { None }
}

/// `paintPolygon(img, pts, value = 255)`: paint a polygon with one value in every channel (a pixel is inside when its centre is,
/// even-odd). → the number of pixels that changed.
pub fn paint_polygon(img: &mut Image, pts: &[(f64, f64)], value: f64) -> usize {
    if pts.len() < 3 {
        return 0;
    }
    let ch = if img.channels == 0 { 1 } else { img.channels };
    let (w, h) = (img.w, img.h);
    let Some((ay, by)) = rows(pts, h) else { return 0 };
    let v8 = to_u8(value);
    let mut n = 0;
    for y in ay..=by {
        for (x0, x1) in runs(pts, y, w) {
            for x in x0..=x1 {
                let mut changed = false;
                for c in 0..ch {
                    let o = (y * w + x) * ch + c;
                    match img.data.get_mut(o) {
                        Some(cell) => {
                            if f64::from(*cell) != value {
                                *cell = v8;
                                changed = true;
                            }
                        }
                        // an index past the array reads `undefined`, which is not `value`; the store is dropped
                        None => changed = true,
                    }
                }
                if changed {
                    n += 1;
                }
            }
        }
    }
    n
}

/// `paintRect(img, x0, y0, x1, y1, value = 255)`.
pub fn paint_rect(img: &mut Image, x0: f64, y0: f64, x1: f64, y1: f64, value: f64) -> usize {
    let (ax, bx, ay, by) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
    paint_polygon(img, &[(ax, ay), (bx, ay), (bx, by), (ax, by)], value)
}

/// `rotateImage(img, deg, { fill = 255 })`: the picture turned `deg` degrees anticlockwise on screen about its middle, each
/// channel on its own; same size.
pub fn rotate_image(img: &Image, deg: f64, fill: u8) -> Result<Image, RasterError> {
    let ch = if img.channels == 0 { 1 } else { img.channels };
    let n = img.w * img.h;
    if ch == 1 {
        let g = rotate_grey(&Bitmap { w: img.w, h: img.h, data: img.data.clone() }, deg, fill)?;
        return Ok(Image { w: g.w, h: g.h, channels: 1, data: g.data, x0: img.x0, y0: img.y0 });
    }
    let mut planes: Vec<Vec<u8>> = Vec::new();
    for c in 0..ch {
        let p: Vec<u8> = (0..n).map(|i| at(&img.data, i * ch + c)).collect();
        planes.push(rotate_grey(&Bitmap { w: img.w, h: img.h, data: p }, deg, fill)?.data);
    }
    let mut out = vec![0u8; n * ch];
    for (c, plane) in planes.iter().enumerate() {
        for i in 0..n {
            put(&mut out, i * ch + c, at(plane, i));
        }
    }
    Ok(Image { data: out, ..img.clone() })
}

/// `eraseRect(bm, x0, y0, x1, y1, { paper = 0 })`: → the number of pixels changed.
pub fn erase_rect(bm: &mut Bitmap, x0: f64, y0: f64, x1: f64, y1: f64, paper: u8) -> usize {
    let ax = x0.min(x1).floor().max(0.0);
    let bx = x0.max(x1).ceil().min(bm.w as f64);
    let ay = y0.min(y1).floor().max(0.0);
    let by = y0.max(y1).ceil().min(bm.h as f64);
    let mut n = 0;
    let (mut y, w) = (ay, bm.w);
    while y < by {
        let mut x = ax;
        while x < bx {
            let o = y as usize * w + x as usize;
            if let Some(c) = bm.data.get_mut(o) {
                if *c != paper {
                    *c = paper;
                    n += 1;
                }
            } else {
                // `undefined !== paper`: counted, the store dropped
                n += 1;
            }
            x += 1.0;
        }
        y += 1.0;
    }
    n
}

/// `erasePolygon(bm, pts, { paper = 0 })`: even-odd fill by pixel centres. → the number of pixels changed.
pub fn erase_polygon(bm: &mut Bitmap, pts: &[(f64, f64)], paper: u8) -> usize {
    if pts.len() < 3 {
        return 0;
    }
    let Some((ay, by)) = rows(pts, bm.h) else { return 0 };
    let w = bm.w;
    let mut n = 0;
    for y in ay..=by {
        for (x0, x1) in runs(pts, y, w) {
            for x in x0..=x1 {
                match bm.data.get_mut(y * w + x) {
                    Some(c) => {
                        if *c != paper {
                            *c = paper;
                            n += 1;
                        }
                    }
                    None => n += 1,
                }
            }
        }
    }
    n
}
