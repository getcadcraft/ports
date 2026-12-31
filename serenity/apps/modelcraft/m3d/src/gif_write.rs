//! gif-write.js (0.17.0) — frames of RGBA bytes to a looping GIF (MW.158), written from the published GIF89a format. [`gif_bytes`] (the
//! whole file at once), [`gif_palette`] (one palette of at most 256 colors for all the frames: the frames' own colors, or median cut),
//! [`GifEncoder`] (a frame at a time) and [`gif_delays`] (hundredths of a second that add up to the real duration). A frame is
//! w × h × 4 bytes, top row first; alpha is ignored unless `transparent` is asked for. One palette serves the whole file; no dithering.
//!
//! Errors are the JS's messages: `gif-size`, `gif-palette`, `gif-frame`.

use crate::js::round;
use std::collections::{HashMap, HashSet};

const MAX_COLORS: usize = 256;
/// Pixels looked at to choose the palette when there are more than 256 colors.
const SAMPLE: f64 = 400_000.0;

/// `b[i]` as the JS reads it in `f[i + 1] << 8` (a byte that is not there is 0).
fn at(f: &[u8], i: usize) -> u32 {
    u32::from(f.get(i).copied().unwrap_or(0))
}

/// A count as a JS number.
fn fu(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `gifDelays(n, delayMs)`: delays in 1/100 s that add up to the real duration, not a rounded rate.
pub fn gif_delays(n: usize, delay_ms: f64) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let (a, b) = (fu(i), fu(i) + 1.0);
            crate::js::min(65535.0, crate::js::max(0.0, round(b * delay_ms / 10.0) - round(a * delay_ms / 10.0)))
        })
        .collect()
}

/// `gifPalette(frames, { transparent })`.
pub fn gif_palette(frames: &[&[u8]], transparent: bool) -> Vec<[u8; 3]> {
    if !transparent {
        return exact_colors(frames, MAX_COLORS).unwrap_or_else(|| median_cut(frames, MAX_COLORS));
    }
    let solid: Vec<Vec<u8>> = frames
        .iter()
        .map(|f| {
            let mut keep = Vec::new();
            let mut i = 0;
            while i < f.len() {
                if at(f, i + 3) >= 128 {
                    keep.extend([at(f, i), at(f, i + 1), at(f, i + 2), 0].map(|v| u8::try_from(v).unwrap_or(0)));
                }
                i += 4;
            }
            keep
        })
        .collect();
    let refs: Vec<&[u8]> = solid.iter().map(Vec::as_slice).collect();
    let p = exact_colors(&refs, MAX_COLORS - 1).unwrap_or_else(|| median_cut(&refs, MAX_COLORS - 1));
    if p.is_empty() { vec![[0, 0, 0]] } else { p }
}

/// The frames' own colors, when there are no more than `max` of them; else `None`.
fn exact_colors(frames: &[&[u8]], max: usize) -> Option<Vec<[u8; 3]>> {
    let mut seen: HashSet<u32> = HashSet::new();
    let mut order: Vec<u32> = Vec::new();
    let mut last: Option<u32> = None;
    for f in frames {
        let mut i = 0;
        while i < f.len() {
            let c = (at(f, i) << 16) | (at(f, i + 1) << 8) | at(f, i + 2);
            i += 4;
            if last == Some(c) {
                continue;
            }
            last = Some(c);
            if !seen.contains(&c) {
                if seen.len() == max {
                    return None;
                }
                seen.insert(c);
                order.push(c);
            }
        }
    }
    Some(order.iter().map(|&c| [(c >> 16) as u8, ((c >> 8) & 255) as u8, (c & 255) as u8]).collect())
}

struct Cell {
    c: [f64; 3],
    n: f64,
}
struct Bx {
    list: Vec<Cell>,
    count: f64,
    axis: usize,
    score: f64,
}
fn make_box(list: Vec<Cell>) -> Bx {
    let (mut lo, mut hi) = ([255.0f64; 3], [0.0f64; 3]);
    let mut count = 0.0;
    for e in &list {
        count += e.n;
        for j in 0..3 {
            if e.c[j] < lo[j] {
                lo[j] = e.c[j];
            }
            if e.c[j] > hi[j] {
                hi[j] = e.c[j];
            }
        }
    }
    let mut axis = 0;
    for j in 1..3 {
        if hi[j] - lo[j] > hi[axis] - lo[axis] {
            axis = j;
        }
    }
    let score = if list.len() > 1 { (hi[axis] - lo[axis]) * count.sqrt() } else { -1.0 };
    Bx { list, count, axis, score }
}

/// Median cut over a sample taken evenly from every frame.
fn median_cut(frames: &[&[u8]], max: usize) -> Vec<[u8; 3]> {
    let total: f64 = frames.iter().map(|f| fu(f.len()) / 4.0).sum();
    // odd, so it does not walk one column of an even width
    let step = (crate::js::max(1.0, (total / SAMPLE).floor()) as usize) | 1;
    let (mut n, mut sr, mut sg, mut sb) = (vec![0.0f64; 32768], vec![0.0f64; 32768], vec![0.0f64; 32768], vec![0.0f64; 32768]);
    let mut pos = 0usize;
    for f in frames {
        let px = f.len() as f64 / 4.0;
        while (pos as f64) < px {
            let i = pos * 4;
            let (r, g, b) = (at(f, i), at(f, i + 1), at(f, i + 2));
            let k = (((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3)) as usize;
            if let (Some(a), Some(x), Some(y), Some(z)) = (n.get_mut(k), sr.get_mut(k), sg.get_mut(k), sb.get_mut(k)) {
                *a += 1.0;
                *x += f64::from(r);
                *y += f64::from(g);
                *z += f64::from(b);
            }
            pos += step;
        }
        // `at -= px`: px is a whole number for a frame of whole pixels
        pos = (pos as f64 - px).max(0.0) as usize;
    }
    let mut cells = Vec::new();
    for k in 0..32768usize {
        let cnt = n.get(k).copied().unwrap_or(0.0);
        if cnt != 0.0 {
            cells.push(Cell {
                c: [
                    sr.get(k).copied().unwrap_or(0.0) / cnt,
                    sg.get(k).copied().unwrap_or(0.0) / cnt,
                    sb.get(k).copied().unwrap_or(0.0) / cnt,
                ],
                n: cnt,
            });
        }
    }
    let mut boxes = vec![make_box(cells)];
    while boxes.len() < max {
        let (mut pick, mut best) = (None, 0.0);
        for (i, b) in boxes.iter().enumerate() {
            if b.score > best {
                best = b.score;
                pick = Some(i);
            }
        }
        let Some(pick) = pick else { break };
        let (a, count) = (boxes.get(pick).map_or(0, |b| b.axis), boxes.get(pick).map_or(0.0, |b| b.count));
        let mut list = boxes.get_mut(pick).map(|b| std::mem::take(&mut b.list)).unwrap_or_default();
        list.sort_by(|x, y| x.c[a].partial_cmp(&y.c[a]).unwrap_or(std::cmp::Ordering::Equal));
        let (mut sum, mut cut) = (0.0, 0usize);
        while cut + 1 < list.len() {
            sum += list.get(cut).map_or(0.0, |e| e.n);
            cut += 1;
            if sum * 2.0 >= count {
                break;
            }
        }
        let right = list.split_off(cut);
        // the JS replaces the picked box in place and appends the other
        if let Some(slot) = boxes.get_mut(pick) {
            *slot = make_box(list);
        }
        boxes.push(make_box(right));
    }
    boxes
        .iter()
        .map(|b| {
            let mut s = [0.0f64; 3];
            for e in &b.list {
                for j in 0..3 {
                    s[j] += e.c[j] * e.n;
                }
            }
            s.map(|v| round(v / b.count) as u8)
        })
        .collect()
}

/// RGB → the nearest palette index (`mapper(palette)`): palette colors map to themselves; others are cached by their 15-bit color.
struct Mapper {
    palette: Vec<[u8; 3]>,
    own: HashMap<u32, usize>,
    cache: Vec<i32>,
}
impl Mapper {
    fn new(palette: &[[u8; 3]]) -> Self {
        let own =
            palette.iter().enumerate().map(|(i, c)| ((u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]), i)).collect();
        Mapper { palette: palette.to_vec(), own, cache: vec![-1; 32768] }
    }
    fn nearest(&self, r: u32, g: u32, b: u32) -> usize {
        let (mut best, mut d) = (0usize, f64::INFINITY);
        for (i, p) in self.palette.iter().enumerate() {
            let sq = |a: u8, v: u32| (f64::from(a) - f64::from(v)).powi(2);
            let e = sq(p[0], r) + sq(p[1], g) + sq(p[2], b);
            if e < d {
                d = e;
                best = i;
            }
        }
        best
    }
    fn run(&mut self, rgba: &[u8], out: &mut [usize]) {
        for (j, o) in out.iter_mut().enumerate() {
            let i = j * 4;
            let (r, g, b) = (at(rgba, i), at(rgba, i + 1), at(rgba, i + 2));
            let c = (r << 16) | (g << 8) | b;
            *o = if let Some(&e) = self.own.get(&c) {
                e
            } else {
                let k = (((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3)) as usize;
                if self.cache.get(k).copied().unwrap_or(0) < 0 {
                    // the cell's middle, so the order of pixels does not matter
                    let v = self.nearest((r & 248) | 4, (g & 248) | 4, (b & 248) | 4);
                    if let Some(slot) = self.cache.get_mut(k) {
                        *slot = i32::try_from(v).unwrap_or(0);
                    }
                }
                usize::try_from(self.cache.get(k).copied().unwrap_or(0)).unwrap_or(0)
            };
        }
    }
}

/// Variable-width LZW of palette indexes, as GIF wants it: the code size byte, sub-blocks of at most 255 bytes, a 0.
fn lzw(pixels: &[usize], min_size: u32, push: &mut Vec<Vec<u8>>) {
    let clear: u32 = 1 << min_size;
    let end = clear + 1;
    const SLOTS: usize = 8191;
    let (mut keys, mut codes) = (vec![0i32; SLOTS], vec![0u32; SLOTS]);
    let (mut next, mut size, mut bits, mut held) = (end + 1, min_size + 1, 0u32, 0u32);
    let mut block = vec![0u8; 256];
    let mut len = 0usize;
    struct W<'a> {
        block: &'a mut Vec<u8>,
        len: &'a mut usize,
        out: &'a mut Vec<Vec<u8>>,
    }
    impl W<'_> {
        fn flush(&mut self) {
            if *self.len == 0 {
                return;
            }
            if let Some(b0) = self.block.get_mut(0) {
                *b0 = u8::try_from(*self.len).unwrap_or(255);
            }
            self.out.push(self.block.get(..*self.len + 1).unwrap_or(&[]).to_vec());
            *self.len = 0;
        }
        fn byte(&mut self, v: u8) {
            *self.len += 1;
            if let Some(slot) = self.block.get_mut(*self.len) {
                *slot = v;
            }
            if *self.len == 255 {
                self.flush();
            }
        }
    }
    let mut w = W { block: &mut block, len: &mut len, out: push };
    w.out.push(vec![u8::try_from(min_size).unwrap_or(2)]);
    let reset = |keys: &mut Vec<i32>, next: &mut u32, size: &mut u32| {
        keys.iter_mut().for_each(|k| *k = 0);
        *next = end + 1;
        *size = min_size + 1;
    };
    let emit = |w: &mut W<'_>, bits: &mut u32, held: &mut u32, size: u32, code: u32| {
        *bits |= code << *held;
        *held += size;
        while *held >= 8 {
            w.byte((*bits & 255) as u8);
            *bits >>= 8;
            *held -= 8;
        }
    };
    reset(&mut keys, &mut next, &mut size);
    emit(&mut w, &mut bits, &mut held, size, clear);
    let mut prefix = pixels.first().copied().unwrap_or(0) as u32;
    for &pk in pixels.iter().skip(1) {
        let k = pk as u32;
        let key = ((prefix << 8) | k) as i32 + 1; // + 1: 0 means an empty slot
        let mut slot = key as usize % SLOTS;
        while keys.get(slot).copied().unwrap_or(0) != 0 && keys.get(slot).copied().unwrap_or(0) != key {
            slot = if slot + 1 == SLOTS { 0 } else { slot + 1 };
        }
        if keys.get(slot).copied().unwrap_or(0) != 0 {
            prefix = codes.get(slot).copied().unwrap_or(0);
            continue;
        }
        emit(&mut w, &mut bits, &mut held, size, prefix);
        if next < 4096 {
            if let (Some(a), Some(b)) = (keys.get_mut(slot), codes.get_mut(slot)) {
                *a = key;
                *b = next;
            }
            // the reader builds each entry one code later than we do, so the width grows after the entry numbered 2^size
            if next == 1 << size && size < 12 {
                size += 1;
            }
            next += 1;
        } else {
            emit(&mut w, &mut bits, &mut held, size, clear);
            reset(&mut keys, &mut next, &mut size);
        }
        prefix = k;
    }
    emit(&mut w, &mut bits, &mut held, size, prefix);
    if next == 1 << size && size < 12 {
        size += 1; // the reader adds one more entry on that last code
    }
    emit(&mut w, &mut bits, &mut held, size, end);
    if held > 0 {
        w.byte((bits & 255) as u8);
    }
    w.flush();
    w.out.push(vec![0]);
}

fn word(v: f64) -> [u8; 2] {
    let n = if v.is_finite() { v as i64 } else { 0 };
    [(n & 255) as u8, ((n >> 8) & 255) as u8]
}

/// `gifEncoder({ w, h, palette, delayMs, loop, transparent })`: a frame at a time.
pub struct GifEncoder {
    w: f64,
    h: f64,
    delay_ms: f64,
    transparent: bool,
    clear_index: usize,
    depth: u32,
    parts: Vec<Vec<u8>>,
    mapper: Mapper,
    indexes: Vec<usize>,
    n: f64,
    ms: f64,
}
impl GifEncoder {
    /// `loop_`: `Some(0)` loops for ever; `None` writes no loop block (the file plays once).
    pub fn new(w: f64, h: f64, palette: &[[u8; 3]], delay_ms: f64, loop_: Option<f64>, transparent: bool) -> Result<Self, &'static str> {
        if !(w >= 1.0 && h >= 1.0 && w <= 65535.0 && h <= 65535.0) {
            return Err("gif-size");
        }
        if palette.is_empty() || palette.len() > MAX_COLORS - usize::from(transparent) {
            return Err("gif-palette");
        }
        let clear_index = palette.len();
        let mut depth = 1u32;
        while (1usize << depth) < palette.len() + usize::from(transparent) {
            depth += 1;
        }
        let mut parts: Vec<Vec<u8>> = Vec::new();
        let mut head = b"GIF89a".to_vec();
        head.extend(word(w));
        head.extend(word(h));
        head.extend([0x80 | 0x70 | u8::try_from(depth - 1).unwrap_or(0), 0, 0]);
        parts.push(head);
        let mut table = vec![0u8; 3 * (1usize << depth)];
        for (i, c) in palette.iter().enumerate() {
            for (j, v) in c.iter().enumerate() {
                if let Some(s) = table.get_mut(i * 3 + j) {
                    *s = *v;
                }
            }
        }
        parts.push(table);
        if let Some(l) = loop_ {
            let mut b = vec![0x21, 0xff, 11];
            b.extend(b"NETSCAPE2.0");
            b.extend([3, 1]);
            b.extend(word(l));
            b.push(0);
            parts.push(b);
        }
        let count = (w * h) as usize;
        Ok(GifEncoder {
            w,
            h,
            delay_ms,
            transparent,
            clear_index,
            depth,
            parts,
            mapper: Mapper::new(palette),
            indexes: vec![0; count],
            n: 0.0,
            ms: 0.0,
        })
    }
    /// `add(rgba, ownMs)`: a frame; `own_ms` gives it its own time.
    pub fn add(&mut self, rgba: &[u8], own_ms: Option<f64>) -> Result<(), &'static str> {
        if fu(rgba.len()) != self.w * self.h * 4.0 {
            return Err("gif-frame");
        }
        let delay = match own_ms {
            None => round((self.n + 1.0) * self.delay_ms / 10.0) - round(self.n * self.delay_ms / 10.0),
            Some(o) => {
                let d = round((self.ms + o) / 10.0) - round(self.ms / 10.0);
                self.ms += o;
                d
            }
        };
        self.n += 1.0;
        let flags: u8 = if self.transparent { 0x09 } else { 0x04 };
        let mut g = vec![0x21, 0xf9, 4, flags];
        g.extend(word(crate::js::min(65535.0, crate::js::max(0.0, delay))));
        g.push(if self.transparent { u8::try_from(self.clear_index).unwrap_or(0) } else { 0 });
        g.push(0);
        self.parts.push(g);
        let mut d = vec![0x2c, 0, 0, 0, 0];
        d.extend(word(self.w));
        d.extend(word(self.h));
        d.push(0);
        self.parts.push(d);
        self.mapper.run(rgba, &mut self.indexes);
        if self.transparent {
            for (j, ix) in self.indexes.iter_mut().enumerate() {
                if at(rgba, j * 4 + 3) < 128 {
                    *ix = self.clear_index;
                }
            }
        }
        lzw(&self.indexes, self.depth.max(2), &mut self.parts);
        Ok(())
    }
    /// `finish()`: the whole file.
    pub fn finish(mut self) -> Vec<u8> {
        self.parts.push(vec![0x3b]);
        self.parts.concat()
    }
}

/// `gifBytes(frames, { w, h, delayMs, loop })`: the whole file at once.
pub fn gif_bytes(frames: &[&[u8]], w: f64, h: f64, delay_ms: f64, loop_: Option<f64>) -> Result<Vec<u8>, &'static str> {
    if frames.is_empty() {
        return Err("gif-frame");
    }
    let mut enc = GifEncoder::new(w, h, &gif_palette(frames, false), delay_ms, loop_, false)?;
    for f in frames {
        enc.add(f, None)?;
    }
    Ok(enc.finish())
}
