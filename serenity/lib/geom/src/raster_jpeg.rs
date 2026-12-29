//! raster/jpeg.js (0.17.0) — a baseline JPEG decoder for scanned drawings, from ITU-T T.81. Baseline and extended-sequential
//! Huffman files with 1 (grey) or 3 (YCbCr) components, any sampling, restart intervals. Progressive (`progressive`),
//! arithmetic-coded, lossless and CMYK files (`jpeg`) are refused exactly as the JS does: it has no progressive decoder, so
//! neither has this one. The file is untrusted: every read is checked, and a byte past the end reads as the JS's `undefined`
//! (0 in an arithmetic context).
//!
//! The arithmetic is the JS's (the 32-bit bit buffer, the doubles of the inverse DCT, `Math.round` as `floor(x + .5)`).

use crate::raster_util::{MAX_BYTES, RasterError, check_size, refuse};

type R<T> = Result<T, RasterError>;

/// What [`jpeg_size`] reads from the frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JpegInfo {
    pub w: usize,
    pub h: usize,
    pub components: usize,
    pub progressive: bool,
}

/// A decoded picture: `channels` is 1 (grey) or 3 (RGB), `data` has `w · h · channels` bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jpeg {
    pub w: usize,
    pub h: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

fn byte(b: &[u8], i: usize) -> Option<u8> {
    b.get(i).copied()
}
/// A byte as the JS reads it in arithmetic: a missing one is 0.
fn z(b: &[u8], i: usize) -> usize {
    usize::from(byte(b, i).unwrap_or(0))
}

/// `isJpeg(bytes)`.
pub fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 4 && byte(b, 0) == Some(0xff) && byte(b, 1) == Some(0xd8)
}

/// `jpegSize(bytes)`: the size, component count and kind from the frame header, or `None`.
pub fn jpeg_size(b: &[u8]) -> Option<JpegInfo> {
    if !is_jpeg(b) {
        return None;
    }
    let mut i = 2usize;
    while i + 9 < b.len() {
        if byte(b, i) != Some(0xff) {
            return None;
        }
        let m = byte(b, i + 1)?;
        if m == 0xff {
            i += 1;
            continue;
        }
        if m == 0xd8 || (0xd0..=0xd7).contains(&m) || m == 0x01 {
            i += 2;
            continue;
        }
        let len = (z(b, i + 2) << 8) | z(b, i + 3);
        if (0xc0..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc {
            return Some(JpegInfo {
                h: (z(b, i + 5) << 8) | z(b, i + 6),
                w: (z(b, i + 7) << 8) | z(b, i + 8),
                components: z(b, i + 9),
                progressive: m == 0xc2,
            });
        }
        if m == 0xda || len < 2 {
            return None;
        }
        i += 2 + len;
    }
    None
}

const ZZ: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56,
    57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// `COS[x*8+u] = c(u)/2 · cos((2x+1)uπ/16)`.
fn cos_table() -> [f64; 64] {
    let mut t = [0f64; 64];
    for x in 0..8usize {
        for u in 0..8usize {
            let c = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            if let Some(cell) = t.get_mut(x * 8 + u) {
                *cell = c / 2.0 * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos();
            }
        }
    }
    t
}

/// A canonical Huffman table: lookup by (length, code).
struct Huff {
    maxcode: [i32; 18],
    valptr: [i32; 17],
    mincode: [i32; 17],
    symbols: Vec<u8>,
}

fn huff(counts: &[u8], symbols: &[u8]) -> Huff {
    let mut h = Huff { maxcode: [-1; 18], valptr: [0; 17], mincode: [0; 17], symbols: symbols.to_vec() };
    let (mut code, mut k) = (0i32, 0i32);
    for l in 1..=16usize {
        let c = i32::from(counts.get(l - 1).copied().unwrap_or(0));
        if let Some(v) = h.valptr.get_mut(l) {
            *v = k;
        }
        if let Some(v) = h.mincode.get_mut(l) {
            *v = code;
        }
        code += c;
        k += c;
        if let Some(v) = h.maxcode.get_mut(l) {
            *v = if c != 0 { code - 1 } else { -1 };
        }
        code <<= 1;
    }
    h
}

#[derive(Clone)]
struct Comp {
    id: Option<u8>,
    hs: usize,
    vs: usize,
    tq: Option<usize>,
    td: usize,
    ta: usize,
    pw: usize,
    plane: Vec<u8>,
    pred: i64,
}

struct Frame {
    w: usize,
    h: usize,
    comps: Vec<Comp>,
}

/// `readJpeg(bytes, { rgb })`: decode a baseline JPEG. `rgb`: three components are stored as red, green, blue (JPEG inside a
/// TIFF).
pub fn read_jpeg(b: &[u8], rgb: bool) -> R<Jpeg> {
    if b.len() > MAX_BYTES {
        return refuse("too_big", "");
    }
    if !is_jpeg(b) {
        return refuse("not_jpeg", "");
    }
    let mut qt: Vec<Option<[i32; 64]>> = vec![None; 16];
    let mut dc: Vec<Option<Huff>> = (0..16).map(|_| None).collect();
    let mut ac: Vec<Option<Huff>> = (0..16).map(|_| None).collect();
    let mut frame: Option<Frame> = None;
    let (mut ri, mut adobe, mut i) = (0usize, -1i32, 2usize);
    while i + 4 <= b.len() {
        if byte(b, i) != Some(0xff) {
            i += 1;
            continue;
        }
        let m = byte(b, i + 1).unwrap_or(0);
        if m == 0xff {
            i += 1;
            continue;
        }
        if m == 0xd8 || m == 0x01 || (0xd0..=0xd7).contains(&m) {
            i += 2;
            continue;
        }
        if m == 0xd9 {
            break;
        }
        let len = (z(b, i + 2) << 8) | z(b, i + 3);
        let seg: &[u8] = b.get(i + 4..(i + 2 + len).min(b.len())).unwrap_or(&[]);
        if len < 2 || i + 2 + len > b.len() {
            return refuse("damaged", "");
        }
        if m == 0xdb {
            let mut p = 0usize;
            while p < seg.len() {
                let (pq, tq) = (z(seg, p) >> 4, z(seg, p) & 15);
                p += 1;
                let mut t = [0i32; 64];
                for zz in ZZ {
                    let v = if pq != 0 { (z(seg, p) << 8) | z(seg, p + 1) } else { z(seg, p) };
                    if let Some(cell) = t.get_mut(zz) {
                        *cell = v as i32;
                    }
                    p += if pq != 0 { 2 } else { 1 };
                }
                if let Some(slot) = qt.get_mut(tq) {
                    *slot = Some(t);
                }
            }
        } else if m == 0xc4 {
            let mut p = 0usize;
            while p + 17 <= seg.len() {
                let (tc, th) = (z(seg, p) >> 4, z(seg, p) & 15);
                let counts = seg.get(p + 1..p + 17).unwrap_or(&[]);
                let n: usize = counts.iter().map(|&c| usize::from(c)).sum();
                let syms = seg.get(p + 17..(p + 17 + n).min(seg.len())).unwrap_or(&[]);
                let h = huff(counts, syms);
                let table = if tc != 0 { &mut ac } else { &mut dc };
                if let Some(slot) = table.get_mut(th) {
                    *slot = Some(h);
                }
                p += 17 + n;
            }
        } else if m == 0xdd {
            ri = (z(seg, 0) << 8) | z(seg, 1);
        } else if m == 0xee && seg.len() >= 12 && seg.get(..5) == Some(b"Adobe".as_slice()) {
            adobe = z(seg, 11) as i32;
        } else if m == 0xc2 {
            return refuse("progressive", "");
        } else if (0xc3..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc && m != 0xc0 && m != 0xc1 {
            return refuse("jpeg", &format!("sof{m:x}"));
        } else if m == 0xc0 || m == 0xc1 {
            if byte(seg, 0) != Some(8) {
                return refuse("jpeg", "precision");
            }
            let h = (z(seg, 1) << 8) | z(seg, 2);
            let w = (z(seg, 3) << 8) | z(seg, 4);
            let nc = z(seg, 5);
            check_size(w as f64, h as f64, 1.0)?;
            if nc != 1 && nc != 3 {
                return refuse("jpeg", "components");
            }
            let mut comps = Vec::new();
            for c in 0..nc {
                comps.push(Comp {
                    id: byte(seg, 6 + c * 3),
                    hs: z(seg, 7 + c * 3) >> 4,
                    vs: z(seg, 7 + c * 3) & 15,
                    tq: byte(seg, 8 + c * 3).map(usize::from),
                    td: 0,
                    ta: 0,
                    pw: 0,
                    plane: Vec::new(),
                    pred: 0,
                });
            }
            if comps.iter().any(|c| c.hs == 0 || c.vs == 0 || c.hs > 4 || c.vs > 4) {
                return refuse("damaged", "");
            }
            frame = Some(Frame { w, h, comps });
        } else if m == 0xda {
            let Some(mut fr) = frame else { return refuse("damaged", "") };
            let ns = z(seg, 0);
            let mut scan: Vec<usize> = Vec::new();
            for c in 0..ns {
                let want = byte(seg, 1 + c * 2);
                let Some(idx) = fr.comps.iter().position(|x| x.id == want) else { return refuse("damaged", "") };
                if let Some(cc) = fr.comps.get_mut(idx) {
                    cc.td = z(seg, 2 + c * 2) >> 4;
                    cc.ta = z(seg, 2 + c * 2) & 15;
                }
                scan.push(idx);
            }
            return decode_scan(b, i + 2 + len, fr, &scan, &qt, &dc, &ac, ri, if rgb { 0 } else { adobe });
        }
        i += 2 + len;
    }
    refuse("damaged", "")
}

/// The JS's bit reader: a 32-bit buffer, the bytes after the `0xff00` stuffing, a marker stops the supply (zeros follow).
struct Bits<'a> {
    b: &'a [u8],
    buf: u32,
    cnt: i32,
    p: usize,
    marker: u8,
}
impl Bits<'_> {
    fn fill(&mut self) {
        while self.cnt <= 24 {
            let mut v = 0u8;
            if self.marker == 0 && self.p < self.b.len() {
                v = byte(self.b, self.p).unwrap_or(0);
                self.p += 1;
                if v == 0xff {
                    match byte(self.b, self.p) {
                        Some(0) => self.p += 1,
                        Some(n) => {
                            self.marker = n;
                            self.p -= 1;
                            v = 0;
                        }
                        // `marker = undefined` is falsy: nothing is set
                        None => {
                            self.p -= 1;
                            v = 0;
                        }
                    }
                }
            }
            self.buf = (self.buf << 8) | u32::from(v);
            self.cnt += 8;
        }
    }
    /// `bits(n)`, shifts taken modulo 32 as JavaScript does.
    fn bits(&mut self, n: usize) -> i64 {
        if n == 0 {
            return 0;
        }
        self.fill();
        let sh = (self.cnt.wrapping_sub(n as i32) & 31) as u32;
        let mask = 1i32.wrapping_shl((n & 31) as u32).wrapping_sub(1);
        let v = ((self.buf >> sh) as i32) & mask;
        self.cnt = self.cnt.wrapping_sub(n as i32);
        i64::from(v)
    }
    fn sym(&mut self, t: &Huff) -> R<usize> {
        let mut code = 0i32;
        for l in 1..=16usize {
            code = (code << 1) | self.bits(1) as i32;
            let (mx, mn) = (t.maxcode.get(l).copied().unwrap_or(-1), t.mincode.get(l).copied().unwrap_or(0));
            if mx >= 0 && code <= mx && code >= mn {
                let k = t.valptr.get(l).copied().unwrap_or(0) + code - mn;
                // a missing symbol is `undefined`, which acts as 0
                return Ok(usize::from(t.symbols.get(k as usize).copied().unwrap_or(0)));
            }
        }
        refuse("damaged", "")
    }
}

/// `ext(v, n)`.
fn ext(v: i64, n: usize) -> i64 {
    let sh = |k: usize| i64::from(1i32.wrapping_shl((k & 31) as u32));
    if n != 0 && v < sh(n.wrapping_sub(1)) { v - sh(n) + 1 } else { v }
}

fn clamp8(r: f64) -> u8 {
    if r < 0.0 {
        0
    } else if r > 255.0 {
        255
    } else {
        r as u8
    }
}

#[allow(clippy::too_many_arguments)]
fn decode_scan(
    b: &[u8],
    pos: usize,
    frame: Frame,
    scan: &[usize],
    qt: &[Option<[i32; 64]>],
    dc: &[Option<Huff>],
    ac: &[Option<Huff>],
    ri: usize,
    adobe: i32,
) -> R<Jpeg> {
    let (w, h) = (frame.w, frame.h);
    let mut comps = frame.comps;
    let hmax = comps.iter().map(|c| c.hs).max().unwrap_or(1);
    let vmax = comps.iter().map(|c| c.vs).max().unwrap_or(1);
    let (mcu_w, mcu_h) = (8 * hmax, 8 * vmax);
    let (mx, my) = (w.div_ceil(mcu_w), h.div_ceil(mcu_h));
    for c in &mut comps {
        c.pw = mx * c.hs * 8;
        c.plane = vec![0u8; c.pw * (my * c.vs * 8)];
        c.pred = 0;
    }
    let cos = cos_table();
    let mut br = Bits { b, buf: 0, cnt: 0, p: pos, marker: 0 };
    let single = scan.len() == 1;
    let first = scan.first().and_then(|&i| comps.get(i)).map(|c| (c.hs, c.vs)).unwrap_or((1, 1));
    let across = if single { (w * first.0).div_ceil(hmax).div_ceil(8) } else { 0 };
    let down = if single { (h * first.1).div_ceil(vmax).div_ceil(8) } else { 0 };
    let todo = if single { across * down } else { mx * my };
    let sw = across;
    let (mut blk, mut tmp) = ([0f64; 64], [0f64; 64]);
    let cf = |i: usize| cos.get(i).copied().unwrap_or(0.0);

    for n in 0..todo {
        if ri != 0 && n > 0 && n % ri == 0 {
            // restart: byte-align, find the RSTn marker, reset the predictors
            br.buf = 0;
            br.cnt = 0;
            loop {
                let p = br.p;
                if p >= b.len() {
                    break;
                }
                let (cur, nx) = (byte(b, p), byte(b, p + 1));
                let is_rst = cur == Some(0xff) && nx.is_some_and(|v| (0xd0..=0xd7).contains(&v));
                if is_rst {
                    break;
                }
                if cur == Some(0xff) && nx != Some(0) && nx != Some(0xff) {
                    break;
                }
                br.p += 1;
            }
            let p = br.p;
            if p < b.len() && byte(b, p) == Some(0xff) && byte(b, p + 1).is_some_and(|v| (0xd0..=0xd7).contains(&v)) {
                br.p += 2;
            }
            br.marker = 0;
            for c in &mut comps {
                c.pred = 0;
            }
        }
        // the blocks of this unit: (component, block x, block y)
        let mut units: Vec<(usize, usize, usize)> = Vec::new();
        if single {
            if let Some(&ci) = scan.first() {
                units.push((ci, n % sw, n / sw));
            }
        } else {
            let (mxi, myi) = (n % mx, n / mx);
            for &ci in scan {
                let (cs_h, cs_v) = comps.get(ci).map(|c| (c.hs, c.vs)).unwrap_or((1, 1));
                for v in 0..cs_v {
                    for hh in 0..cs_h {
                        units.push((ci, mxi * cs_h + hh, myi * cs_v + v));
                    }
                }
            }
        }
        for (ci, bx, by) in units {
            let Some(c) = comps.get_mut(ci) else { continue };
            let td = dc.get(c.td).and_then(|t| t.as_ref());
            let ta = ac.get(c.ta).and_then(|t| t.as_ref());
            let q = c.tq.and_then(|t| qt.get(t)).and_then(|t| t.as_ref());
            let (Some(td), Some(ta), Some(q)) = (td, ta, q) else { return refuse("damaged", "") };
            let mut coef = [0i32; 64];
            let s = br.sym(td)?;
            let d = br.bits(s);
            c.pred += ext(d, s);
            if let Some(c0) = coef.get_mut(0) {
                *c0 = (c.pred as f64 * f64::from(q.first().copied().unwrap_or(0))) as i64 as i32;
            }
            let mut k = 1usize;
            while k < 64 {
                let rs = br.sym(ta)?;
                let (r, sz) = (rs >> 4, rs & 15);
                if sz == 0 {
                    if r == 15 {
                        k += 16;
                        continue;
                    }
                    break;
                }
                k += r;
                if k > 63 {
                    break;
                }
                let zk = ZZ.get(k).copied().unwrap_or(0);
                let v = ext(br.bits(sz), sz) * i64::from(q.get(zk).copied().unwrap_or(0));
                if let Some(cell) = coef.get_mut(zk) {
                    *cell = v as i32;
                }
                k += 1;
            }
            // inverse DCT, rows then columns
            for y in 0..8usize {
                for x in 0..8usize {
                    let mut s2 = 0.0;
                    for u in 0..8usize {
                        s2 += cf(x * 8 + u) * f64::from(coef.get(y * 8 + u).copied().unwrap_or(0));
                    }
                    if let Some(cell) = tmp.get_mut(y * 8 + x) {
                        *cell = s2;
                    }
                }
            }
            for x in 0..8usize {
                for y in 0..8usize {
                    let mut s2 = 0.0;
                    for v in 0..8usize {
                        s2 += cf(y * 8 + v) * tmp.get(v * 8 + x).copied().unwrap_or(0.0);
                    }
                    if let Some(cell) = blk.get_mut(y * 8 + x) {
                        *cell = s2;
                    }
                }
            }
            let o = by * 8 * c.pw + bx * 8;
            for y in 0..8usize {
                for x in 0..8usize {
                    let v = (blk.get(y * 8 + x).copied().unwrap_or(0.0) + 128.0 + 0.5).floor();
                    let v = if v < 0.0 {
                        0
                    } else if v > 255.0 {
                        255
                    } else {
                        v as u8
                    };
                    if let Some(cell) = c.plane.get_mut(o + y * c.pw + x) {
                        *cell = v;
                    }
                }
            }
        }
        let m = br.marker;
        if m != 0 && !(0xd0..=0xd7).contains(&m) && br.cnt <= 0 && n + 1 < todo {
            break; // the data ended early: the rest stays grey
        }
    }
    let nc = comps.len();
    let mut data = vec![0u8; w * h * if nc == 1 { 1 } else { 3 }];
    let up = |c: &Comp, x: usize, y: usize| -> u8 { c.plane.get((y * c.vs / vmax) * c.pw + (x * c.hs / hmax)).copied().unwrap_or(0) };
    let (Some(c0), c1, c2) = (comps.first(), comps.get(1), comps.get(2)) else { return refuse("damaged", "") };
    for y in 0..h {
        for x in 0..w {
            if nc == 1 {
                if let Some(cell) = data.get_mut(y * w + x) {
                    *cell = c0.plane.get(y * c0.pw + x).copied().unwrap_or(0);
                }
                continue;
            }
            let (Some(c1), Some(c2)) = (c1, c2) else { continue };
            let o = (y * w + x) * 3;
            let yy = f64::from(up(c0, x, y));
            let (u1, u2) = (up(c1, x, y), up(c2, x, y));
            let px: [u8; 3] = if adobe == 0 {
                [up(c0, x, y), u1, u2]
            } else {
                let (cb, cr) = (f64::from(u1) - 128.0, f64::from(u2) - 128.0);
                [clamp8(yy + 1.402 * cr), clamp8(yy - 0.344136 * cb - 0.714136 * cr), clamp8(yy + 1.772 * cb)]
            };
            for (k, v) in px.iter().enumerate() {
                if let Some(cell) = data.get_mut(o + k) {
                    *cell = *v;
                }
            }
        }
    }
    Ok(Jpeg { w, h, channels: if nc == 1 { 1 } else { 3 }, data })
}
