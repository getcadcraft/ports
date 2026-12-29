//! raster/util.js and the connected-piece labelling of raster/image.js (0.17.0), shared by the five apps that read scans: the
//! limits, [`RasterError`] / [`refuse`], [`check_size`], [`bytes_of`], and [`label`] (the 8-connected ink pieces of a bitmap).
//!
//! The JS `Workspace` hands out scratch typed arrays that live between calls so that hot loops allocate nothing, and its
//! contents are not cleared unless asked: every caller writes a cell before it reads it. Here a function allocates what it
//! needs (zeroed), which gives the same results; there is no `Workspace` type.

/// One picture (the same cap as pictures.js).
pub const MAX_PIXELS: f64 = 100e6;
/// One file.
pub const MAX_BYTES: usize = 128 * 1024 * 1024;
/// Pages of a TIFF.
pub const MAX_PAGES: usize = 200;
/// What one trace works on at once (a window keeps a bigger sheet possible).
pub const MAX_TRACE_PIXELS: f64 = 64e6;

/// A refusal: `key` is a language key suffix (the apps print `scan.err.<key>`), `detail` the extra text (may be empty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterError {
    pub key: String,
    pub detail: String,
}
impl RasterError {
    /// `new RasterError(key, detail)`.
    pub fn new(key: &str, detail: &str) -> Self {
        RasterError { key: key.to_string(), detail: detail.to_string() }
    }
    /// The error's message: `key` or `key: detail`.
    pub fn message(&self) -> String {
        if self.detail.is_empty() { self.key.clone() } else { format!("{}: {}", self.key, self.detail) }
    }
}
impl std::fmt::Display for RasterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}
impl std::error::Error for RasterError {}

/// `refuse(key, detail)`: the `Err` the JS throws.
pub fn refuse<T>(key: &str, detail: &str) -> Result<T, RasterError> {
    Err(RasterError::new(key, detail))
}

/// `checkSize(w, h, channels)`: check a picture's size before allocating for it.
pub fn check_size(w: f64, h: f64, channels: f64) -> Result<(), RasterError> {
    let int = |x: f64| x.is_finite() && x.trunc() == x;
    if !int(w) || !int(h) || w < 1.0 || h < 1.0 {
        return refuse("size", "");
    }
    let num = |x: f64| {
        if x == x.trunc() && x.abs() < 1e15 { format!("{}", x as i64) } else { format!("{x}") }
    };
    if w * h > MAX_PIXELS {
        return refuse("pixels", &format!("{}x{}", num(w), num(h)));
    }
    if w * h * channels > 4.0 * MAX_PIXELS {
        return refuse("pixels", &format!("{}x{}", num(w), num(h)));
    }
    Ok(())
}

/// `bytesOf(b)`: the bytes as they are (the JS makes a Uint8Array view of an ArrayBuffer or array).
pub fn bytes_of(b: &[u8]) -> &[u8] {
    b
}

/// A bitmap or grey picture: `data` has `w · h` cells (bitmap: 1 = ink, 0 = paper; grey: 0 black … 255 paper). Pixel (x, y)
/// has its top-left corner at (x, y); y runs down.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

/// What [`label`] makes: `lab` has `w · h` cells (0 = paper, 1… = piece), `info` has 5 per piece (area, x0, y0, x1, y1; the
/// piece with label c is at `(c − 1) · 5`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Labels {
    pub count: usize,
    pub lab: Vec<i32>,
    pub info: Vec<i32>,
}
impl Labels {
    /// The five numbers of piece `c` (0-based).
    pub fn piece(&self, c: usize) -> [i32; 5] {
        let g = |k: usize| self.info.get(c * 5 + k).copied().unwrap_or(0);
        [g(0), g(1), g(2), g(3), g(4)]
    }
}

fn at8(v: &[u8], i: usize) -> u8 {
    v.get(i).copied().unwrap_or(0)
}

/// `label(bm)`: label the 8-connected ink pieces of a bitmap.
pub fn label(bm: &Bitmap) -> Labels {
    let (w, h) = (bm.w, bm.h);
    let n = w * h;
    let mut lab = vec![0i32; n];
    let mut stack = vec![0i32; n.max(16)];
    let mut info: Vec<i32> = Vec::new();
    let mut count = 0usize;
    for s in 0..n {
        let free = lab.get(s).copied().unwrap_or(1) == 0;
        if at8(&bm.data, s) == 0 || !free {
            continue;
        }
        count += 1;
        let (mut sp, mut area) = (0usize, 0i32);
        let (mut x0, mut y0, mut x1, mut y1) = (w as i32, h as i32, 0i32, 0i32);
        if let Some(c) = stack.get_mut(sp) {
            *c = s as i32;
        }
        sp += 1;
        if let Some(l) = lab.get_mut(s) {
            *l = count as i32;
        }
        while sp > 0 {
            sp -= 1;
            let p = stack.get(sp).copied().unwrap_or(0) as usize;
            let x = p % w;
            let y = (p - x) / w;
            area += 1;
            x0 = x0.min(x as i32);
            x1 = x1.max(x as i32);
            y0 = y0.min(y as i32);
            y1 = y1.max(y as i32);
            for dy in -1i64..=1 {
                let yy = y as i64 + dy;
                if yy < 0 || yy >= h as i64 {
                    continue;
                }
                for dx in -1i64..=1 {
                    let xx = x as i64 + dx;
                    if xx < 0 || xx >= w as i64 || (dx == 0 && dy == 0) {
                        continue;
                    }
                    let q = yy as usize * w + xx as usize;
                    if at8(&bm.data, q) != 0 && lab.get(q).copied() == Some(0) {
                        if let Some(l) = lab.get_mut(q) {
                            *l = count as i32;
                        }
                        if let Some(c) = stack.get_mut(sp) {
                            *c = q as i32;
                        }
                        sp += 1;
                    }
                }
            }
        }
        info.extend_from_slice(&[area, x0, y0, x1, y1]);
    }
    Labels { count, lab, info }
}
