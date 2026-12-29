//! raster/tiff.js (0.17.0) — a TIFF reader for scanned drawings and large pictures. The file is untrusted. From the TIFF 6.0
//! specification, the BigTIFF header (magic 43, 64-bit offsets) and ITU-T T.6: uncompressed, PackBits, LZW (with the
//! horizontal predictor) and CCITT Group 4; 1/2/4/8/16 bits, grey, palette and RGB(A); strips or tiles; interleaved or
//! separate colour planes; several pages; reduced copies (NewSubfileType bit 0, or sub-pages by tag 330).
//!
//! Baseline JPEG inside a TIFF (compression 7) is decoded by [`crate::raster_jpeg::read_jpeg`] (a segment holding no bytes still
//! decodes to zeros, as in the JS; progressive files are refused as the JS refuses them). `blobSource` is a browser Blob wrapper:
//! implement [`Source`].
//! Deviations: a read that falls outside the bytes is `damaged` (the JS throws a RangeError); sizes, tile sizes and strip
//! offsets given as rationals or as negative numbers are refused as `size` / `damaged` / read as empty rather than guessed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use crate::raster_ccitt::decode_g4;
use crate::raster_jpeg::read_jpeg;
use crate::raster_util::{MAX_BYTES, MAX_PAGES, RasterError, check_size, refuse};

type R<T> = Result<T, RasterError>;

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}
fn b8(v: &[u8], i: usize) -> u8 {
    v.get(i).copied().unwrap_or(0)
}
fn set8(v: &mut [u8], i: usize, x: u8) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}

/// `isTiff(b)`: the header says II*\0, MM\0* or the 64-bit form.
pub fn is_tiff(b: &[u8]) -> bool {
    b.len() > 8
        && ((b8(b, 0) == 0x49 && b8(b, 1) == 0x49 && (b8(b, 2) == 42 || b8(b, 2) == 43) && b8(b, 3) == 0)
            || (b8(b, 0) == 0x4d && b8(b, 1) == 0x4d && b8(b, 2) == 0 && (b8(b, 3) == 42 || b8(b, 3) == 43)))
}

fn type_size(t: u16) -> usize {
    match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 | 16 | 17 | 18 => 8,
        _ => 0,
    }
}
const MAX_DIRS: usize = MAX_PAGES * 4;
const MAX_WHOLE: usize = 2 * 1024 * 1024 * 1024;
const MAX_SEGMENT: f64 = 400e6;

/// A tag's values: numbers, or (JPEGTables, tag 347) bytes.
#[derive(Debug, Clone, PartialEq)]
pub enum TagVal {
    Nums(Vec<f64>),
    Bytes(Vec<u8>),
}
/// One directory: its tags and its sub-directories (tag 330).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dir {
    pub tags: HashMap<u16, TagVal>,
    pub sub: Vec<Dir>,
}
impl Dir {
    fn has(&self, k: u16) -> bool {
        self.tags.contains_key(&k)
    }
    fn nums(&self, k: u16) -> Option<&Vec<f64>> {
        match self.tags.get(&k) {
            Some(TagVal::Nums(v)) => Some(v),
            _ => None,
        }
    }
    /// `one(tags, k, d)`.
    fn one(&self, k: u16, d: f64) -> f64 {
        self.nums(k).and_then(|v| v.first().copied()).unwrap_or(d)
    }
}

/// What the directory walk found.
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    pub dirs: Vec<Dir>,
    pub le: bool,
    pub big: bool,
}

struct View<'a> {
    d: &'a [u8],
    le: bool,
}
impl View<'_> {
    fn bytes<const N: usize>(&self, o: usize) -> R<[u8; N]> {
        let s = self.d.get(o..o + N).ok_or_else(|| RasterError::new("damaged", ""))?;
        let mut a = [0u8; N];
        a.copy_from_slice(s);
        Ok(a)
    }
    fn u16(&self, o: usize) -> R<u16> {
        let a = self.bytes::<2>(o)?;
        Ok(if self.le { u16::from_le_bytes(a) } else { u16::from_be_bytes(a) })
    }
    fn i16(&self, o: usize) -> R<i16> {
        Ok(self.u16(o)? as i16)
    }
    fn u32(&self, o: usize) -> R<u32> {
        let a = self.bytes::<4>(o)?;
        Ok(if self.le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    }
    fn i32(&self, o: usize) -> R<i32> {
        Ok(self.u32(o)? as i32)
    }
    /// A 64-bit value that must be a safe integer.
    fn u64(&self, o: usize) -> R<f64> {
        let hi = f64::from(self.u32(o + if self.le { 4 } else { 0 })?);
        let lo = f64::from(self.u32(o + if self.le { 0 } else { 4 })?);
        let v = hi * 4294967296.0 + lo;
        if v > 9007199254740991.0 {
            return refuse("damaged", "");
        }
        Ok(v)
    }
}

/// The directories of a file. `rd(offset, length)` gives those bytes (fewer at the end of the file).
fn directory_walk(size: usize, rd: &mut dyn FnMut(usize, usize) -> R<Vec<u8>>) -> R<Walk> {
    if size <= 8 {
        return refuse("not_tiff", "");
    }
    let head = rd(0, size.min(16))?;
    if !is_tiff(&head) {
        return refuse("not_tiff", "");
    }
    let le = b8(&head, 0) == 0x49;
    let hv = View { d: &head, le };
    let big = hv.u16(2)? == 43;
    if big && (head.len() < 16 || hv.u16(4)? != 8) {
        return refuse("damaged", "");
    }
    let first = if big { hv.u64(8)? } else { f64::from(hv.u32(4)?) };
    let (n_len, entry, off_len, inline) = if big { (8usize, 20usize, 8usize, 8usize) } else { (2, 12, 4, 4) };
    let mut seen: HashSet<u64> = HashSet::new();
    let mut total = 0usize;
    struct One {
        dir: Dir,
        next: f64,
    }
    let mut one_dir = |off: f64, rd: &mut dyn FnMut(usize, usize) -> R<Vec<u8>>| -> R<Option<One>> {
        if seen.contains(&(off as u64)) || off + n_len as f64 > size as f64 || total >= MAX_DIRS {
            return Ok(None);
        }
        seen.insert(off as u64);
        total += 1;
        let off = off as usize;
        let nb = rd(off, n_len)?;
        let nv = View { d: &nb, le };
        let n = if big { nv.u64(0)? } else { f64::from(nv.u16(0)?) };
        if n > 4096.0 || (off + n_len) as f64 + n * entry as f64 + off_len as f64 > size as f64 {
            return refuse("damaged", "");
        }
        let n = n as usize;
        let block = rd(off + n_len, n * entry + off_len)?;
        let dv = View { d: &block, le };
        let mut tags: HashMap<u16, TagVal> = HashMap::new();
        for i in 0..n {
            let e = i * entry;
            let tag = dv.u16(e)?;
            let ty = dv.u16(e + 2)?;
            let count = if big { dv.u64(e + 4)? } else { f64::from(dv.u32(e + 4)?) };
            let each = type_size(ty);
            if each == 0 || count > 1e8 {
                continue;
            }
            let cap = (count as usize).min(if ty == 2 { 4096 } else { 1 << 20 });
            let bytes_len = each as f64 * count;
            let mut data: Vec<u8> = Vec::new();
            let mut use_block = true;
            let mut at = e + if big { 12 } else { 8 };
            if bytes_len > inline as f64 {
                let p = if big { dv.u64(at)? } else { f64::from(dv.u32(at)?) };
                if p + bytes_len > size as f64 {
                    return refuse("damaged", "");
                }
                data = rd(p as usize, cap * each)?;
                use_block = false;
                at = 0;
            }
            let dsrc: &[u8] = if use_block { &block } else { &data };
            if tag == 347 && (ty == 7 || ty == 1) {
                let end = (at + cap).min(dsrc.len());
                tags.insert(tag, TagVal::Bytes(dsrc.get(at.min(end)..end).unwrap_or(&[]).to_vec()));
                continue;
            }
            let d = View { d: dsrc, le };
            let mut vals = Vec::with_capacity(cap.min(4096));
            for k in 0..cap {
                let p = at + k * each;
                let v = match ty {
                    3 => f64::from(d.u16(p)?),
                    4 | 13 => f64::from(d.u32(p)?),
                    16 | 18 => d.u64(p)?,
                    1 | 7 | 2 | 6 => f64::from(b8(dsrc, p)),
                    5 => {
                        let den = d.u32(p + 4)?;
                        f64::from(d.u32(p)?) / if den == 0 { 1.0 } else { f64::from(den) }
                    }
                    8 => f64::from(d.i16(p)?),
                    9 => f64::from(d.i32(p)?),
                    _ => f64::from(d.u32(p)?),
                };
                vals.push(v);
            }
            tags.insert(tag, TagVal::Nums(vals));
        }
        let next = if big { dv.u64(n * entry)? } else { f64::from(dv.u32(n * entry)?) };
        Ok(Some(One { dir: Dir { tags, sub: Vec::new() }, next }))
    };
    let mut dirs: Vec<Dir> = Vec::new();
    let mut off = first;
    while off != 0.0 && dirs.len() < MAX_PAGES * 2 {
        let Some(mut r) = one_dir(off, rd)? else { break };
        let subs: Vec<f64> = r.dir.nums(330).map(|v| v.iter().take(16).copied().collect()).unwrap_or_default();
        for s in subs {
            if let Some(sr) = one_dir(s, rd)? {
                r.dir.sub.push(sr.dir);
            }
        }
        dirs.push(r.dir);
        off = r.next;
    }
    if dirs.is_empty() {
        return refuse("damaged", "");
    }
    Ok(Walk { dirs, le, big })
}

fn mem_reader(b: &[u8]) -> impl FnMut(usize, usize) -> R<Vec<u8>> + '_ {
    move |o, n| Ok(b.get(o.min(b.len())..(o.saturating_add(n)).min(b.len())).unwrap_or(&[]).to_vec())
}

/// `walkNow(b)`.
fn walk_now(b: &[u8]) -> R<Walk> {
    if b.len() > MAX_WHOLE {
        return refuse("too_big", "");
    }
    directory_walk(b.len(), &mut mem_reader(b))
}

/// `directories(b)`.
pub fn directories(b: &[u8]) -> R<Walk> {
    if b.len() > MAX_BYTES {
        return refuse("too_big", "");
    }
    if !is_tiff(b) {
        return refuse("not_tiff", "");
    }
    walk_now(b)
}

/// What `describe` makes of one directory.
#[derive(Debug, Clone, PartialEq)]
pub struct Describe {
    pub w: f64,
    pub h: f64,
    /// NaN when tag 258 is present but empty (JS `undefined`)
    pub bits: f64,
    pub samples: f64,
    pub compression: f64,
    pub photometric: f64,
    pub dpi: Option<(f64, f64)>,
}

fn describe(t: &Dir) -> Describe {
    let (w, h) = (t.one(256, 0.0), t.one(257, 0.0));
    let bits = match t.tags.get(&258) {
        None => 1.0,
        Some(TagVal::Nums(v)) => v.first().copied().unwrap_or(f64::NAN),
        Some(TagVal::Bytes(_)) => f64::NAN,
    };
    let (unit, xr, yr) = (t.one(296, 2.0), t.one(282, 0.0), t.one(283, 0.0));
    let dpi = if xr > 0.0 && yr > 0.0 && unit != 1.0 {
        Some((if unit == 3.0 { xr * 2.54 } else { xr }, if unit == 3.0 { yr * 2.54 } else { yr }))
    } else {
        None
    };
    Describe { w, h, bits, samples: t.one(277, 1.0), compression: t.one(259, 1.0), photometric: t.one(262, 1.0), dpi }
}

/// `tiffInfo(bytes)`: the pages' directories read, nothing decoded.
pub fn tiff_info(bytes: &[u8]) -> R<Vec<Describe>> {
    let w = directories(bytes)?;
    Ok(w.dirs.iter().map(describe).collect())
}

fn pack_bits(src: &[u8], out: &mut [u8], out_len: usize) -> usize {
    let (mut i, mut o) = (0usize, 0usize);
    while i < src.len() && o < out_len {
        let n = i32::from(b8(src, i) as i8);
        i += 1;
        if n >= 0 {
            let c = ((n + 1) as usize).min(src.len() - i).min(out_len - o);
            for k in 0..c {
                set8(out, o + k, b8(src, i + k));
            }
            i += (n + 1) as usize;
            o += c;
        } else if n != -128 {
            let c = ((1 - n) as usize).min(out_len - o);
            let v = b8(src, i);
            i += 1;
            for k in 0..c {
                set8(out, o + k, v);
            }
            o += c;
        }
    }
    o
}

/// TIFF LZW (MSB first, "early change" at 511/1023/2047). Output is capped at `out_len`.
fn lzw(src: &[u8], out: &mut [u8], out_len: usize) -> R<usize> {
    let mut pfx = vec![-1i32; 4096];
    let mut sfx = vec![0u8; 4096];
    let mut len = vec![0i32; 4096];
    for i in 0..256usize {
        set_i(&mut pfx, i, -1);
        set8(&mut sfx, i, i as u8);
        set_i(&mut len, i, 1);
    }
    let (mut bits, mut nb, mut ip, mut o) = (0u32, 0u32, 0usize, 0usize);
    let (mut next, mut width, mut prev) = (258usize, 9u32, -1i32);
    while o < out_len {
        while nb < width && ip < src.len() {
            bits = (bits << 8) | u32::from(b8(src, ip));
            ip += 1;
            nb += 8;
        }
        if nb < width {
            break;
        }
        let code = ((bits >> (nb - width)) & ((1 << width) - 1)) as usize;
        nb -= width;
        bits &= (1u32 << nb) - 1;
        if code == 257 {
            break;
        }
        if code == 256 {
            next = 258;
            width = 9;
            prev = -1;
            continue;
        }
        let mut entry = code as i32;
        if code >= next {
            if prev < 0 || code > next {
                return refuse("damaged", "");
            }
            entry = prev;
        }
        let l = get_i(&len, entry as usize) as usize;
        let extra = usize::from(code >= next);
        let total = l + extra;
        let mut p = (o + l) as i64 - 1;
        let mut c = entry;
        while c >= 0 && p >= o as i64 {
            if (p as usize) < out_len {
                set8(out, p as usize, b8(&sfx, c as usize));
            }
            p -= 1;
            c = get_i(&pfx, c as usize);
        }
        let first = b8(out, o);
        if extra == 1 && o + l < out_len {
            set8(out, o + l, first);
        }
        if prev >= 0 && next < 4096 {
            set_i(&mut pfx, next, prev);
            set8(&mut sfx, next, first);
            let pl = get_i(&len, prev as usize);
            set_i(&mut len, next, pl + 1);
            next += 1;
        }
        o += total;
        if !(code >= next && extra == 0) {
            prev = code as i32;
        }
        if extra == 1 {
            prev = next as i32 - 1;
        }
        width = if next >= 2047 {
            12
        } else if next >= 1023 {
            11
        } else if next >= 511 {
            10
        } else {
            9
        };
    }
    Ok(o.min(out_len))
}
fn get_i(v: &[i32], i: usize) -> i32 {
    v.get(i).copied().unwrap_or(0)
}
fn set_i(v: &mut [i32], i: usize, x: i32) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}

/// A directory as the page that is decoded (`layoutOf`).
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub w: usize,
    pub h: usize,
    pub bits: u32,
    pub samples: usize,
    pub compression: u32,
    pub photometric: i64,
    pub dpi: Option<(f64, f64)>,
    pub planar: bool,
    pub planes: usize,
    pub predictor: f64,
    pub fill: f64,
    pub tiled: bool,
    pub tw: usize,
    pub th: usize,
    pub nx: usize,
    pub ny: usize,
    pub offsets: Vec<f64>,
    pub counts: Option<Vec<f64>>,
    pub cm: Option<Vec<f64>>,
    /// the alpha sample's index, or None
    pub alpha_at: Option<usize>,
    pub channels: usize,
    pub tables: Option<Vec<u8>>,
    pub subtype: f64,
}

fn js_str(x: f64) -> String {
    if x.is_nan() {
        "undefined".to_string()
    } else if x == x.trunc() && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// `layoutOf(t)`: a directory → the page as it is decoded, or a refusal with its key.
pub fn layout_of(t: &Dir) -> R<Layout> {
    let d = describe(t);
    let (w, h, bits, samples, compression, photometric) = (d.w, d.h, d.bits, d.samples, d.compression, d.photometric);
    if !(w >= 1.0 && h >= 1.0) || w > 1e6 || h > 1e6 || w != w.trunc() || h != h.trunc() {
        return refuse("size", "");
    }
    let planar = t.one(284, 1.0) == 2.0 && samples > 1.0;
    if ![1.0, 2.0, 4.0, 8.0, 16.0].contains(&bits) {
        return refuse("bits", &js_str(bits));
    }
    if ![1.0, 2.0, 3.0, 4.0].contains(&samples) {
        return refuse("samples", &js_str(samples));
    }
    if ![0.0, 1.0, 2.0, 3.0].contains(&photometric) && !(photometric == 6.0 && compression == 7.0) {
        return refuse("photometric", &js_str(photometric));
    }
    if ![1.0, 4.0, 5.0, 7.0, 32773.0].contains(&compression) {
        let d = if compression == 8.0 || compression == 32946.0 { "deflate".to_string() } else { js_str(compression) };
        return refuse("compression", &d);
    }
    if compression == 4.0 && (bits != 1.0 || samples != 1.0) {
        return refuse("compression", "g4");
    }
    if compression == 7.0 && (bits != 8.0 || (samples != 1.0 && samples != 3.0)) {
        return refuse("compression", "jpeg");
    }
    if photometric == 3.0 && samples != 1.0 {
        return refuse("photometric", "palette");
    }
    let predictor = t.one(317, 1.0);
    if predictor != 1.0 && compression != 4.0 && compression != 7.0 && !(predictor == 2.0 && (bits == 8.0 || bits == 16.0)) {
        return refuse("predictor", &js_str(predictor));
    }
    let tiled = t.has(322) || t.has(324);
    let tw = if tiled { t.one(322, 0.0) } else { w };
    let th = if tiled {
        t.one(323, 0.0)
    } else {
        let s = t.one(278, h);
        1.0f64.max(h.min(if s != 0.0 && !s.is_nan() { s } else { h }))
    };
    if !(tw >= 1.0 && th >= 1.0) || tw > 1e6 || th > 1e6 || (tiled && tw * th > 16e6) || tw != tw.trunc() || th != th.trunc() {
        return refuse("damaged", "");
    }
    let (offsets, counts) = if tiled { (t.nums(324), t.nums(325)) } else { (t.nums(273), t.nums(279)) };
    let nx = (w / tw).ceil() as usize;
    let ny = (h / th).ceil() as usize;
    let planes = if planar { samples as usize } else { 1 };
    let Some(offsets) = offsets.filter(|o| !o.is_empty() && o.len() >= nx * ny * planes) else {
        return refuse("damaged", "");
    };
    let extra = t.one(338, 0.0);
    let alpha_at = if (extra == 1.0 || extra == 2.0) && ((photometric == 2.0 && samples == 4.0) || (photometric <= 1.0 && samples == 2.0)) {
        Some(samples as usize - 1)
    } else {
        None
    };
    let cm = t.nums(320).cloned();
    let channels = if photometric == 2.0 || photometric == 6.0 {
        if samples >= 3.0 { 3 } else { 1 }
    } else if (photometric == 3.0 && cm.is_some()) || (compression == 7.0 && samples == 3.0) {
        3
    } else {
        1
    };
    let tables = match t.tags.get(&347) {
        Some(TagVal::Bytes(b)) => Some(b.clone()),
        _ => None,
    };
    Ok(Layout {
        w: w as usize,
        h: h as usize,
        bits: bits as u32,
        samples: samples as usize,
        compression: compression as u32,
        photometric: photometric as i64,
        dpi: d.dpi,
        planar,
        planes,
        predictor,
        fill: t.one(266, 1.0),
        tiled,
        tw: tw as usize,
        th: th as usize,
        nx,
        ny,
        offsets: offsets.clone(),
        counts: counts.cloned(),
        cm,
        alpha_at,
        channels,
        tables,
        subtype: t.one(254, 0.0),
    })
}

/// `kindOf(l)`.
pub fn kind_of(l: &Layout) -> &'static str {
    if l.photometric == 3 {
        "palette"
    } else if l.channels == 3 {
        if l.alpha_at.is_some() { "rgba" } else { "rgb" }
    } else if l.bits == 1 {
        "bilevel"
    } else {
        "grey"
    }
}

/// Where a segment's bytes are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub i: usize,
    pub rows: usize,
    pub start: usize,
    pub len: usize,
}

/// `segmentAt(l, col, row, plane, size)`.
pub fn segment_at(l: &Layout, col: usize, row: usize, plane: usize, size: usize) -> Segment {
    let i = (plane * l.ny + row) * l.nx + col;
    let rows = if l.tiled { l.th } else { l.th.min(l.h.saturating_sub(row * l.th)) };
    let start_f = l.offsets.get(i).copied().unwrap_or(f64::NAN);
    let start = if start_f >= 0.0 && start_f.is_finite() { start_f.min(1e15) as usize } else { size };
    let len_f = match l.counts.as_ref().and_then(|c| c.get(i)) {
        Some(c) => *c,
        None => size.saturating_sub(start) as f64,
    };
    let room = size.saturating_sub(start.min(size)) as f64;
    let len = if len_f.is_nan() { 0.0 } else { len_f.min(room).max(0.0) };
    Segment { i, rows, start, len: len as usize }
}

/// `decodeSegment(l, le, src, rows)`: the bytes of one segment → its samples, 8 bits each, `rows × tw × spp`.
pub fn decode_segment(l: &Layout, le: bool, src: &[u8], rows: usize) -> R<Vec<u8>> {
    let (bits, compression, predictor, photometric, tw) = (l.bits as usize, l.compression, l.predictor, l.photometric, l.tw);
    let spp = if l.planar { 1 } else { l.samples };
    if (tw * rows * spp) as f64 > MAX_SEGMENT {
        return refuse("pixels", &format!("{tw}x{rows}"));
    }
    let mut src: Vec<u8> = src.to_vec();
    if l.fill == 2.0 && compression != 7 {
        for v in &mut src {
            *v = v.reverse_bits();
        }
    }
    if compression == 4 {
        let g = decode_g4(&src, tw, rows, true).data;
        return Ok(g.iter().map(|&v| if (v == 1) == (photometric == 0) { 0 } else { 255 }).collect());
    }
    let mut out = vec![0u8; tw * rows * spp];
    if compression == 7 {
        if src.is_empty() {
            return Ok(out);
        }
        let mut stream: Vec<u8> = src.clone();
        if let Some(t) = l.tables.as_ref().filter(|t| t.len() > 4) {
            // the shared tables (tag 347) go before this segment's own marks
            if src.len() > 2 && src.first() == Some(&0xff) && src.get(1) == Some(&0xd8) {
                let tl = t.len();
                let cut = if t.get(tl - 2) == Some(&0xff) && t.get(tl - 1) == Some(&0xd9) { tl - 2 } else { tl };
                stream = t.get(..cut).unwrap_or(&[]).to_vec();
                stream.extend_from_slice(src.get(2..).unwrap_or(&[]));
            }
        }
        if !(stream.first() == Some(&0xff) && stream.get(1) == Some(&0xd8)) {
            return refuse("compression", "jpeg");
        }
        let j = read_jpeg(&stream, photometric != 6)?;
        let n = spp.min(j.channels);
        let (cw, ch) = (tw.min(j.w), rows.min(j.h));
        for y in 0..ch {
            for x in 0..cw {
                for c in 0..n {
                    let v = j.data.get((y * j.w + x) * j.channels + c).copied().unwrap_or(0);
                    set8(&mut out, (y * tw + x) * spp + c, v);
                }
            }
        }
        return Ok(out);
    }
    let row_bytes = (tw * spp * bits).div_ceil(8);
    let mut raw = if bits == 8 { std::mem::take(&mut out) } else { vec![0u8; row_bytes * rows] };
    let raw_len = raw.len();
    match compression {
        1 => {
            let n = raw_len.min(src.len());
            if let (Some(d), Some(s)) = (raw.get_mut(..n), src.get(..n)) {
                d.copy_from_slice(s);
            }
        }
        32773 => {
            pack_bits(&src, &mut raw, raw_len);
        }
        5 => {
            lzw(&src, &mut raw, raw_len)?;
        }
        _ => {}
    }
    if predictor == 2.0 && bits == 8 {
        for y in 0..rows {
            let o = y * row_bytes;
            for x in spp..row_bytes {
                let v = b8(&raw, o + x).wrapping_add(b8(&raw, o + x - spp));
                set8(&mut raw, o + x, v);
            }
        }
    } else if predictor == 2.0 && bits == 16 {
        for y in 0..rows {
            let o = y * row_bytes;
            for x in spp..tw * spp {
                let p = o + x * 2;
                let q = p - spp * 2;
                let rd = |i: usize| -> u32 {
                    if le {
                        u32::from(b8(&raw, i)) | (u32::from(b8(&raw, i + 1)) << 8)
                    } else {
                        (u32::from(b8(&raw, i)) << 8) | u32::from(b8(&raw, i + 1))
                    }
                };
                let v = (rd(p) + rd(q)) & 0xffff;
                if le {
                    set8(&mut raw, p, (v & 255) as u8);
                    set8(&mut raw, p + 1, (v >> 8) as u8);
                } else {
                    set8(&mut raw, p, (v >> 8) as u8);
                    set8(&mut raw, p + 1, (v & 255) as u8);
                }
            }
        }
    }
    if bits == 8 {
        return Ok(raw);
    }
    let maxv = (1usize << bits.min(8)) - 1;
    let mut out = vec![0u8; tw * rows * spp];
    for y in 0..rows {
        let o = y * row_bytes;
        for k in 0..tw * spp {
            let v = if bits == 16 {
                b8(&raw, o + k * 2 + usize::from(le))
            } else {
                let bit_pos = k * bits;
                ((usize::from(b8(&raw, o + (bit_pos >> 3))) >> (8 - bits - (bit_pos & 7))) & maxv) as u8
            };
            set8(&mut out, y * tw * spp + k, v);
        }
    }
    Ok(out)
}

/// A window of the picture being filled.
#[derive(Debug, Clone, PartialEq)]
pub struct Win {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub channels: usize,
    pub data: Vec<u8>,
    pub alpha: Option<Vec<u8>>,
}

/// `paintSegment(l, parts, rows, sx, sy, win)`: the samples of one segment (every plane) painted into the window, the segment's
/// top left corner being at (sx, sy) of the picture.
pub fn paint_segment(l: &Layout, parts: &[Vec<u8>], rows: usize, sx: usize, sy: usize, win: &mut Win) {
    let (tw, photometric, bits) = (l.tw, l.photometric, l.bits);
    let spp = if l.planar { 1 } else { l.samples };
    let x0 = win.x.max(sx);
    let x1 = (win.x + win.w).min(sx + tw).min(l.w);
    let y0 = win.y.max(sy);
    let y1 = (win.y + win.h).min(sy + rows).min(l.h);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let out = win.channels;
    let empty: Vec<u8> = Vec::new();
    let part = |c: usize| -> &Vec<u8> { if l.planar { parts.get(c).unwrap_or(&empty) } else { parts.first().unwrap_or(&empty) } };
    let off = |c: usize| if l.planar { 0 } else { c };
    if l.compression == 4 {
        for y in y0..y1 {
            for x in x0..x1 {
                let v = b8(part(0), (y - sy) * tw + x - sx);
                let o = ((y - win.y) * win.w + x - win.x) * out;
                set8(&mut win.data, o, v);
                if out == 3 {
                    set8(&mut win.data, o + 1, v);
                    set8(&mut win.data, o + 2, v);
                }
            }
        }
        return;
    }
    let pal = photometric == 3 && l.cm.is_some();
    let n = 1usize << bits;
    let scale = if bits == 8 || bits == 16 || l.compression == 7 { 1.0 } else { 255.0 / (((1u32 << bits) - 1) as f64) };
    let straight = !l.planar && l.channels == 3 && out == 3 && !pal && spp == 3;
    let cm_at = |i: usize| -> u8 {
        let v = l.cm.as_ref().and_then(|c| c.get(i)).copied().unwrap_or(0.0);
        ((v as i64 as i32) >> 8) as u8
    };
    for y in y0..y1 {
        let row = (y - sy) * tw;
        let wrow = ((y - win.y) * win.w) as i64 - win.x as i64;
        if straight {
            let a = (row + x0 - sx) * 3;
            let b = (row + x1 - sx) * 3;
            let s = part(0).get(a..b.min(part(0).len().max(a))).unwrap_or(&[]).to_vec();
            let dst = (wrow + x0 as i64) as usize * 3;
            for (k, v) in s.iter().enumerate() {
                set8(&mut win.data, dst + k, *v);
            }
            continue;
        }
        for x in x0..x1 {
            let i = (row + x - sx) * spp;
            let o = ((wrow + x as i64) as usize) * out;
            if pal {
                let idx = usize::from(b8(part(0), i));
                set8(&mut win.data, o, cm_at(idx));
                set8(&mut win.data, o + 1, cm_at(n + idx));
                set8(&mut win.data, o + 2, cm_at(2 * n + idx));
            } else if l.channels == 3 {
                for c in 0..3 {
                    set8(&mut win.data, o + c, b8(part(c), i + off(c)));
                }
            } else {
                let mut v = js_round(f64::from(b8(part(0), i)) * scale);
                if photometric == 0 {
                    v = 255.0 - v;
                }
                set8(&mut win.data, o, v as i64 as u8);
                if out == 3 {
                    set8(&mut win.data, o + 1, v as i64 as u8);
                    set8(&mut win.data, o + 2, v as i64 as u8);
                }
            }
            if let (Some(a), Some(ai)) = (win.alpha.as_mut(), l.alpha_at) {
                let v = js_round(f64::from(b8(part(ai), i + off(ai))) * scale);
                set8(a, (wrow + x as i64) as usize, v as i64 as u8);
            }
        }
    }
}

/// What `readTiff` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct TiffImage {
    pub w: usize,
    pub h: usize,
    /// 1 or 3, interleaved, 8 bit
    pub channels: usize,
    pub data: Vec<u8>,
    pub bilevel: bool,
    pub dpi: Option<(f64, f64)>,
}

/// `readTiff(bytes, page)`.
pub fn read_tiff(b: &[u8], page: usize) -> R<TiffImage> {
    let Walk { dirs, le, .. } = directories(b)?;
    let Some(t) = dirs.get(page) else { return refuse("page", &page.to_string()) };
    check_size(t.one(256, 0.0), t.one(257, 0.0), 1.0)?;
    let l = layout_of(t)?;
    let (w, h) = (l.w, l.h);
    let mut win = Win { x: 0, y: 0, w, h, channels: l.channels, data: vec![0u8; w * h * l.channels], alpha: None };
    for row in 0..l.ny {
        for col in 0..l.nx {
            let mut parts: Vec<Vec<u8>> = Vec::new();
            let mut rows = 0;
            for p in 0..l.planes {
                let s = segment_at(&l, col, row, p, b.len());
                rows = s.rows;
                let a = s.start.min(b.len());
                let e = b.len().min(s.start.saturating_add(s.len));
                parts.push(decode_segment(&l, le, b.get(a..e.max(a)).unwrap_or(&[]), s.rows)?);
            }
            paint_segment(&l, &parts, rows, col * l.tw, row * l.th, &mut win);
        }
    }
    Ok(TiffImage { w, h, channels: l.channels, data: win.data, bilevel: l.bits == 1 && l.samples == 1, dpi: l.dpi })
}

/// A page and its reduced copies, widest first (the page itself first).
#[derive(Debug, Clone)]
pub struct PageDirs<'a> {
    pub dir: &'a Dir,
    pub levels: Vec<&'a Dir>,
}

/// `pagesOf(dirs)`.
pub fn pages_of(dirs: &[Dir]) -> Vec<PageDirs<'_>> {
    let mut pages: Vec<(&Dir, Vec<&Dir>)> = Vec::new();
    for t in dirs {
        if ((t.one(254, 0.0) as i64) & 1) != 0
            && let Some(last) = pages.last_mut()
        {
            last.1.push(t);
            continue;
        }
        pages.push((t, t.sub.iter().collect()));
    }
    pages
        .into_iter()
        .map(|(dir, copies)| {
            let (w, h) = (dir.one(256, 0.0), dir.one(257, 0.0));
            let mut smaller: Vec<&Dir> = copies
                .into_iter()
                .filter(|c| {
                    let (cw, ch) = (c.one(256, 0.0), c.one(257, 0.0));
                    cw >= 1.0 && ch >= 1.0 && cw < w && ch <= h
                })
                .collect();
            smaller.sort_by(|a, b| b.one(256, 0.0).partial_cmp(&a.one(256, 0.0)).unwrap_or(std::cmp::Ordering::Equal));
            let mut levels = vec![dir];
            levels.extend(smaller);
            PageDirs { dir, levels }
        })
        .collect()
}

/// What `openTiff` / `tiffLayout` list for a page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageInfo {
    pub w: usize,
    pub h: usize,
    pub tile_w: usize,
    pub tile_h: usize,
    pub tiled: bool,
    pub bits: u32,
    pub kind: &'static str,
    pub dpi: Option<(f64, f64)>,
    pub levels: Vec<(usize, usize)>,
}

/// `listed(p)`: a reduced copy we cannot read is left out; the page itself is refused with its key.
fn listed(p: &PageDirs<'_>) -> R<(PageInfo, Vec<Layout>)> {
    let l = layout_of(p.dir)?;
    let mut levels = vec![l.clone()];
    for c in p.levels.iter().skip(1) {
        if let Ok(x) = layout_of(c) {
            levels.push(x);
        }
    }
    let info = PageInfo {
        w: l.w,
        h: l.h,
        tile_w: l.tw,
        tile_h: l.th,
        tiled: l.tiled,
        bits: l.bits,
        kind: kind_of(&l),
        dpi: l.dpi,
        levels: levels.iter().map(|x| (x.w, x.h)).collect(),
    };
    Ok((info, levels))
}

/// `tiffLayout(bytes)`: the pages as `openTiff` lists them, without waiting (bytes in memory).
pub fn tiff_layout(bytes: &[u8]) -> R<Vec<PageInfo>> {
    let w = walk_now(bytes)?;
    pages_of(&w.dirs).iter().map(|p| listed(p).map(|x| x.0)).collect()
}

/// A place the file is read from, piece by piece.
pub trait Source {
    fn size(&self) -> usize;
    fn read(&mut self, offset: usize, length: usize) -> Vec<u8>;
}

/// `bytesSource(bytes)`: a source that counts its reads.
#[derive(Debug, Clone)]
pub struct BytesSource {
    pub bytes: Vec<u8>,
    pub reads: usize,
    pub bytes_read: usize,
}
impl BytesSource {
    pub fn new(bytes: &[u8]) -> Self {
        BytesSource { bytes: bytes.to_vec(), reads: 0, bytes_read: 0 }
    }
}
impl Source for BytesSource {
    fn size(&self) -> usize {
        self.bytes.len()
    }
    fn read(&mut self, o: usize, n: usize) -> Vec<u8> {
        self.reads += 1;
        let a = o.min(self.bytes.len());
        let b = o.saturating_add(n).min(self.bytes.len());
        let out = self.bytes.get(a..b).unwrap_or(&[]).to_vec();
        self.bytes_read += out.len();
        out
    }
}

/// `stats` of an opened file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub reads: usize,
    pub bytes: usize,
    pub tiles: usize,
}

/// What `readRegion` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
    pub alpha: Option<Vec<u8>>,
}

struct OpenPage {
    info: Option<PageInfo>,
    error: Option<RasterError>,
    levels: Vec<Layout>,
}

/// `openTiff(source, {cacheBytes})`: an opened file; only the tiles or strips a window touches are read.
pub struct OpenTiff<S: Source> {
    source: S,
    le: bool,
    pages: Vec<OpenPage>,
    pub stats: Stats,
    cache: VecDeque<(String, Rc<Vec<u8>>)>,
    held: usize,
    cache_bytes: usize,
}

impl<S: Source> OpenTiff<S> {
    /// `openTiff`. `cache_bytes` defaults to 48 MiB in the JS.
    pub fn open(mut source: S, cache_bytes: usize) -> R<Self> {
        let size = source.size();
        let walk = directory_walk(size, &mut |o, n| Ok(source.read(o, n)))?;
        let raw = pages_of(&walk.dirs);
        let mut pages: Vec<OpenPage> = Vec::new();
        for p in &raw {
            match listed(p) {
                Ok((info, levels)) => pages.push(OpenPage { info: Some(info), error: None, levels }),
                Err(e) => pages.push(OpenPage { info: None, error: Some(e), levels: Vec::new() }),
            }
        }
        if let Some(e) = pages.first().and_then(|p| p.error.clone()) {
            return Err(e);
        }
        Ok(OpenTiff { source, le: walk.le, pages, stats: Stats::default(), cache: VecDeque::new(), held: 0, cache_bytes })
    }

    /// The listed pages (None for one that cannot be read).
    pub fn pages(&self) -> Vec<Option<PageInfo>> {
        self.pages.iter().map(|p| p.info.clone()).collect()
    }
    /// Bytes held by the cache.
    pub fn cached(&self) -> usize {
        self.held
    }
    /// The source (to read its counters).
    pub fn source(&self) -> &S {
        &self.source
    }

    fn read(&mut self, o: usize, n: usize) -> Vec<u8> {
        self.stats.reads += 1;
        self.stats.bytes += n;
        self.source.read(o, n)
    }

    fn segment(&mut self, l: &Layout, id: &str, col: usize, row: usize, plane: usize) -> R<Rc<Vec<u8>>> {
        let size = self.source.size();
        let s = segment_at(l, col, row, plane, size);
        let key = format!("{id}:{}", s.i);
        if let Some(pos) = self.cache.iter().position(|(k, _)| *k == key)
            && let Some(e) = self.cache.remove(pos)
        {
            let d = e.1.clone();
            self.cache.push_back(e);
            return Ok(d);
        }
        let src = if s.len > 0 { self.read(s.start, s.len) } else { Vec::new() };
        let data = Rc::new(decode_segment(l, self.le, &src, s.rows)?);
        self.stats.tiles += 1;
        if data.len() <= self.cache_bytes {
            self.held += data.len();
            self.cache.push_back((key, data.clone()));
            while self.held > self.cache_bytes {
                match self.cache.pop_front() {
                    Some((_, v)) => self.held -= v.len(),
                    None => break,
                }
            }
        }
        Ok(data)
    }

    /// `readRegion(page, level, x, y, w, h)`.
    pub fn read_region(&mut self, page: usize, level: usize, x: f64, y: f64, w: f64, h: f64) -> R<Region> {
        let Some(p) = self.pages.get(page) else { return refuse("page", &page.to_string()) };
        if let Some(e) = &p.error {
            return Err(e.clone());
        }
        let Some(l) = p.levels.get(level).cloned() else { return refuse("page", &format!("{page}.{level}")) };
        let x = 0f64.max(x.floor());
        let y = 0f64.max(y.floor());
        let w = w.floor().min(l.w as f64 - x);
        let h = h.floor().min(l.h as f64 - y);
        check_size(w, h, 3.0)?;
        let (xi, yi, wi, hi) = (x as usize, y as usize, w as usize, h as usize);
        let mut win = Win {
            x: xi,
            y: yi,
            w: wi,
            h: hi,
            channels: 3,
            data: vec![0u8; wi * hi * 3],
            alpha: if l.alpha_at.is_some() { Some(vec![0u8; wi * hi]) } else { None },
        };
        let id = format!("{page}.{level}");
        let size = self.source.size();
        let row_bytes = (l.tw * (if l.planar { 1 } else { l.samples }) * l.bits as usize).div_ceil(8);
        let by_rows = !l.tiled && l.compression == 1 && l.predictor == 1.0 && row_bytes * l.th > 4 * 1024 * 1024;
        let mut row = yi / l.th;
        while row * l.th < yi + hi {
            let mut col = xi / l.tw;
            while col * l.tw < xi + wi {
                let mut parts: Vec<Vec<u8>> = Vec::new();
                let mut rows = 0;
                let mut top = row * l.th;
                for pl in 0..l.planes {
                    if by_rows {
                        let s = segment_at(&l, col, row, pl, size);
                        let from = yi.saturating_sub(row * l.th);
                        let to = s.rows.min((yi + hi).saturating_sub(row * l.th));
                        let n = (to.saturating_sub(from) * row_bytes).min(s.len.saturating_sub(from * row_bytes));
                        let src = if n > 0 { self.read(s.start + from * row_bytes, n) } else { Vec::new() };
                        parts.push(decode_segment(&l, self.le, &src, to.saturating_sub(from))?);
                        self.stats.tiles += 1;
                        rows = to.saturating_sub(from);
                        top = row * l.th + from;
                    } else {
                        parts.push((*self.segment(&l, &id, col, row, pl)?).clone());
                        rows = segment_at(&l, col, row, pl, size).rows;
                    }
                }
                paint_segment(&l, &parts, rows, col * l.tw, top, &mut win);
                col += 1;
            }
            row += 1;
        }
        Ok(Region { w: wi, h: hi, rgb: win.data, alpha: win.alpha })
    }
}
