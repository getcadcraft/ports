//! gif-read.js (0.17.0, MW.1363) — an animated GIF to composed RGBA frames, from the published GIF87a / GIF89a format.
//!
//! `read_gif(bytes, max_frames, max_side, on_frame)` → the size of the frames given back (after `max_side`) and of the file's, the loop count (None: plays once, 0: for
//! ever, n: n more times), each frame's delay and its whole canvas as it looks while that frame shows (`rgba`; None when `on_frame` took it), and the limits applied.
//! Errors carry the JS codes: `not-gif`, `truncated`, `too-big` (over 64 megapixels), `no-frames`, `bad-data`. Delays of 0 or 1 hundredths are read as 100 ms, as browsers do.
//! Disposal 2 clears to see-through, 3 restores.

use std::collections::BTreeMap;

/// `MAX_CANVAS`: the most pixels a canvas or a frame may have.
pub const MAX_CANVAS: f64 = 64e6;

/// Why a file could not be read (the JS error codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GifError {
    NotGif,
    Truncated,
    TooBig,
    NoFrames,
    BadData,
}
impl GifError {
    pub fn code(self) -> &'static str {
        match self {
            GifError::NotGif => "not-gif",
            GifError::Truncated => "truncated",
            GifError::TooBig => "too-big",
            GifError::NoFrames => "no-frames",
            GifError::BadData => "bad-data",
        }
    }
}
type R<T> = Result<T, GifError>;

/// A limit that was applied.
#[derive(Clone, Debug, PartialEq)]
pub enum GifNote {
    Thinned { from: usize, to: usize },
    Scaled { from_w: usize, from_h: usize, to_w: usize, to_h: usize },
    Single,
}

/// One frame given back.
#[derive(Clone, Debug, PartialEq)]
pub struct GifFrame {
    pub rgba: Option<Vec<u8>>,
    pub delay_ms: u32,
}

/// What `readGif` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Gif {
    pub width: usize,
    pub height: usize,
    pub source_width: usize,
    pub source_height: usize,
    pub loop_count: Option<u16>,
    pub total: usize,
    pub frames: Vec<GifFrame>,
    pub notes: Vec<GifNote>,
}

struct Desc {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    interlace: bool,
    lct: Option<(usize, usize)>,
    disposal: u8,
    transparent: i32,
    delay: u32,
    min_size: u8,
    data: usize,
}
struct Scan {
    width: usize,
    height: usize,
    gct: Option<(usize, usize)>,
    loop_count: Option<u16>,
    frames: Vec<Desc>,
}

fn at(b: &[u8], p: usize) -> u8 {
    b.get(p).copied().unwrap_or(0)
}
fn u16at(b: &[u8], p: usize) -> usize {
    usize::from(at(b, p)) | (usize::from(at(b, p.saturating_add(1))) << 8)
}

/// Walk the blocks without unpacking any picture.
fn scan(b: &[u8]) -> R<Scan> {
    if b.len() < 6 || !b.starts_with(b"GIF8") || !matches!(at(b, 4), b'7' | b'9') || at(b, 5) != b'a' {
        return Err(GifError::NotGif);
    }
    if b.len() < 13 {
        return Err(GifError::Truncated);
    }
    let (width, height) = (u16at(b, 6), u16at(b, 8));
    if width == 0 || height == 0 {
        return Err(GifError::BadData);
    }
    if (width * height) as f64 > MAX_CANVAS {
        return Err(GifError::TooBig);
    }
    let mut p = 13_usize;
    let mut gct = None;
    if at(b, 10) & 0x80 != 0 {
        let n = 2_usize << (at(b, 10) & 7);
        if p + 3 * n > b.len() {
            return Err(GifError::Truncated);
        }
        gct = Some((p, 3 * n));
        p += 3 * n;
    }
    let need = |p: usize, n: usize| if p + n > b.len() { Err(GifError::Truncated) } else { Ok(()) };
    let skip_blocks = |p: &mut usize| -> R<()> {
        loop {
            need(*p, 1)?;
            let n = usize::from(at(b, *p));
            *p += 1;
            if n == 0 {
                return Ok(());
            }
            need(*p, n)?;
            *p += n;
        }
    };
    let mut frames = Vec::new();
    let mut loop_count = None;
    let mut gce: Option<(u8, i32, u32)> = None;
    loop {
        need(p, 1)?;
        let id = at(b, p);
        p += 1;
        match id {
            0x3b => break,
            0x21 => {
                need(p, 1)?;
                let label = at(b, p);
                p += 1;
                if label == 0xf9 {
                    need(p, 1)?;
                    let n = usize::from(at(b, p));
                    if n >= 4 {
                        need(p, n + 1)?;
                        let f = at(b, p + 1);
                        gce = Some(((f >> 2) & 7, if f & 1 != 0 { i32::from(at(b, p + 4)) } else { -1 }, u16at(b, p + 2) as u32));
                    }
                    skip_blocks(&mut p)?;
                } else if label == 0xff {
                    need(p, 1)?;
                    let n = usize::from(at(b, p));
                    need(p, n + 1)?;
                    let app = b.get(p + 1..p + 1 + n).unwrap_or(&[]);
                    p += n + 1;
                    if app == b"NETSCAPE2.0" || app == b"ANIMEXTS1.0" {
                        loop {
                            need(p, 1)?;
                            let m = usize::from(at(b, p));
                            p += 1;
                            if m == 0 {
                                break;
                            }
                            need(p, m)?;
                            if m >= 3 && at(b, p) == 1 {
                                loop_count = Some(u16at(b, p + 1) as u16);
                            }
                            p += m;
                        }
                    } else {
                        skip_blocks(&mut p)?;
                    }
                } else {
                    skip_blocks(&mut p)?; // comment, plain text
                }
            }
            0x2c => {
                need(p, 9)?;
                let (disposal, transparent, delay) = gce.take().unwrap_or((0, -1, 0));
                let packed = at(b, p + 8);
                let mut f = Desc {
                    x: u16at(b, p),
                    y: u16at(b, p + 2),
                    w: u16at(b, p + 4),
                    h: u16at(b, p + 6),
                    interlace: packed & 0x40 != 0,
                    lct: None,
                    disposal,
                    transparent,
                    delay,
                    min_size: 0,
                    data: 0,
                };
                p += 9;
                if packed & 0x80 != 0 {
                    let n = 2_usize << (packed & 7);
                    need(p, 3 * n)?;
                    f.lct = Some((p, 3 * n));
                    p += 3 * n;
                }
                if (f.w * f.h) as f64 > MAX_CANVAS {
                    return Err(GifError::TooBig);
                }
                need(p, 1)?;
                f.min_size = at(b, p);
                p += 1;
                f.data = p;
                skip_blocks(&mut p)?;
                frames.push(f);
            }
            _ => return Err(GifError::BadData),
        }
    }
    if frames.is_empty() {
        return Err(GifError::NoFrames);
    }
    Ok(Scan { width, height, gct, loop_count, frames })
}

/// The sub-blocks starting at `p`, joined.
fn joined(b: &[u8], p: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut q = p;
    while at(b, q) != 0 {
        let n = usize::from(at(b, q));
        out.extend_from_slice(b.get(q + 1..(q + 1 + n).min(b.len())).unwrap_or(&[]));
        q += n + 1;
    }
    out
}

/// GIF's variable-width LZW → `count` palette indexes. A full table without a clear code stays at 12 bits.
fn unlzw(data: &[u8], min_size: u8, count: usize) -> R<Vec<u8>> {
    if !(1..=11).contains(&min_size) {
        return Err(GifError::BadData);
    }
    let clear = 1_usize << min_size;
    let end = clear + 1;
    let mut prefix = [-1_i32; 4096];
    let mut suffix = [0_u8; 4096];
    let mut first = [0_u8; 4096];
    let mut length = [0_usize; 4096];
    for i in 0..clear {
        suffix[i] = i as u8;
        first[i] = i as u8;
        length[i] = 1;
    }
    let mut out = vec![0_u8; count];
    let (mut size, mut next, mut old) = (usize::from(min_size) + 1, end + 1, -1_i32);
    let (mut bits, mut held, mut p, mut o) = (0_u32, 0_usize, 0_usize, 0_usize);
    while o < count {
        while held < size {
            let Some(&byte) = data.get(p) else { return Err(GifError::Truncated) };
            p += 1;
            bits |= u32::from(byte) << held;
            held += 8;
        }
        let code = (bits & ((1_u32 << size) - 1)) as usize;
        bits >>= size;
        held -= size;
        if code == clear {
            size = usize::from(min_size) + 1;
            next = end + 1;
            old = -1;
            continue;
        }
        if code == end {
            break;
        }
        if code > next || (code == next && old < 0) {
            return Err(GifError::BadData);
        }
        if old >= 0 && next < 4096 {
            let od = old as usize;
            prefix[next] = old;
            first[next] = first[od];
            length[next] = length[od] + 1;
            suffix[next] = if code == next { first[od] } else { first[code] };
            next += 1;
            if next == 1 << size && size < 12 {
                size += 1;
            }
        }
        let n = length[code];
        let mut c = code as i32;
        let mut q = (o + n) as i64 - 1;
        while c >= 0 {
            if q >= 0 && (q as usize) < count {
                out[q as usize] = suffix[c as usize];
            }
            c = prefix[c as usize];
            q -= 1;
        }
        o += n;
        old = code as i32;
    }
    if o < count {
        return Err(GifError::Truncated);
    }
    Ok(out)
}

/// `interlaceRows(h)`: the order rows arrive in for an interlaced picture: every 8th from 0, every 8th from 4, every 4th from 2, every 2nd from 1.
pub fn interlace_rows(h: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for (start, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
        out.extend((start..h).step_by(step));
    }
    out
}

/// A float stored in a `Uint8ClampedArray`: clamped to 0…255 and rounded, halves to the even.
fn clamp8(x: f64) -> u8 {
    if x.is_nan() || x <= 0.0 {
        return 0;
    }
    if x >= 255.0 {
        return 255;
    }
    let f = x.floor();
    let v = if x - f < 0.5 {
        f
    } else if x - f > 0.5 || f % 2.0 != 0.0 {
        f + 1.0
    } else {
        f
    };
    v as u8
}

/// `scaleDown(src, sw, sh, w, h)`: box filter down to w × h; colours are weighted by alpha, so a see-through neighbour does not darken an edge.
pub fn scale_down(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0_u8; w * h * 4];
    for y in 0..h {
        let y0 = (y * sh) / h;
        let y1 = (y0 + 1).max(((y + 1) * sh) / h);
        for x in 0..w {
            let x0 = (x * sw) / w;
            let x1 = (x0 + 1).max(((x + 1) * sw) / w);
            let (mut r, mut g, mut bl, mut a) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
            for j in y0..y1 {
                for i in x0..x1 {
                    let k = (j * sw + i) * 4;
                    let al = f64::from(at(src, k + 3));
                    r += f64::from(at(src, k)) * al;
                    g += f64::from(at(src, k + 1)) * al;
                    bl += f64::from(at(src, k + 2)) * al;
                    a += al;
                }
            }
            let o = (y * w + x) * 4;
            if a != 0.0 {
                if let Some(px) = out.get_mut(o..o + 4) {
                    px.copy_from_slice(&[clamp8(r / a), clamp8(g / a), clamp8(bl / a), clamp8(a / ((y1 - y0) * (x1 - x0)) as f64)]);
                }
            }
        }
    }
    out
}

/// What `onFrame(rgba, delayMs, i, n, width, height)` of the JS is given.
pub type OnFrame<'a> = &'a mut dyn FnMut(&[u8], u32, usize, usize, usize, usize);

/// `readGif(bytes, { maxFrames, maxSide, onFrame })` (JS defaults: 240 and 1024). With `on_frame` each frame is handed over as it is composed and not kept.
pub fn read_gif(bytes: &[u8], max_frames: f64, max_side: f64, mut on_frame: Option<OnFrame<'_>>) -> R<Gif> {
    let g = scan(bytes)?;
    let (sw, sh) = (g.width, g.height);
    let total = g.frames.len();
    let mut notes = Vec::new();
    let delays: Vec<u32> = g.frames.iter().map(|f| if f.delay <= 1 { 100 } else { f.delay * 10 }).collect();
    // which source frames are kept: all, or `max_frames` spread evenly; a dropped frame's time goes to the one kept before it
    let n = (total as f64).min(max_frames.max(1.0)) as usize;
    let mut keep: BTreeMap<usize, u32> = BTreeMap::new();
    for i in 0..n {
        keep.insert((i * total) / n, 0);
    }
    let mut cur = 0;
    for (i, d) in delays.iter().enumerate() {
        if keep.contains_key(&i) {
            cur = i;
        }
        if let Some(t) = keep.get_mut(&cur) {
            *t += d;
        }
    }
    if n < total {
        notes.push(GifNote::Thinned { from: total, to: n });
    }
    let k = (max_side / sw.max(sh) as f64).min(1.0);
    let w = (cc_m3d::js::round(sw as f64 * k) as usize).max(1);
    let h = (cc_m3d::js::round(sh as f64 * k) as usize).max(1);
    if k < 1.0 {
        notes.push(GifNote::Scaled { from_w: sw, from_h: sh, to_w: w, to_h: h });
    }
    if total == 1 {
        notes.push(GifNote::Single);
    }
    let mut canvas = vec![0_u8; sw * sh * 4];
    let mut frames = Vec::new();
    let mut out = 0;
    let last = keep.keys().next_back().copied().unwrap_or(0);
    for fi in 0..=last {
        let Some(f) = g.frames.get(fi) else { break };
        let (po, pl) = f.lct.or(g.gct).ok_or(GifError::BadData)?;
        let pal = bytes.get(po..po + pl).unwrap_or(&[]);
        let before = (f.disposal == 3).then(|| canvas.clone());
        if f.w != 0 && f.h != 0 {
            let px = unlzw(&joined(bytes, f.data), f.min_size, f.w * f.h)?;
            let rows = f.interlace.then(|| interlace_rows(f.h));
            for r in 0..f.h {
                let y = f.y + rows.as_ref().map_or(r, |rows| rows.get(r).copied().unwrap_or(0));
                if y >= sh {
                    continue;
                }
                for x in 0..f.w.min(sw.saturating_sub(f.x)) {
                    let c = usize::from(px.get(r * f.w + x).copied().unwrap_or(0));
                    if c as i32 == f.transparent || c * 3 + 2 >= pal.len() {
                        continue;
                    }
                    let o = (y * sw + f.x + x) * 4;
                    if let Some(dst) = canvas.get_mut(o..o + 4) {
                        dst.copy_from_slice(&[at(pal, c * 3), at(pal, c * 3 + 1), at(pal, c * 3 + 2), 255]);
                    }
                }
            }
        }
        if let Some(&delay_ms) = keep.get(&fi) {
            let rgba = if k < 1.0 { scale_down(&canvas, sw, sh, w, h) } else { canvas.clone() };
            if let Some(cb) = on_frame.as_mut() {
                cb(&rgba, delay_ms, out, n, w, h);
                frames.push(GifFrame { rgba: None, delay_ms });
            } else {
                frames.push(GifFrame { rgba: Some(rgba), delay_ms });
            }
            out += 1;
        }
        if f.disposal == 2 {
            for y in f.y..sh.min(f.y + f.h) {
                let (a, z) = ((y * sw + f.x) * 4, (y * sw + sw.min(f.x + f.w)) * 4);
                if let Some(s) = canvas.get_mut(a..z.max(a)) {
                    s.fill(0);
                }
            }
        } else if let Some(bf) = before {
            canvas = bf;
        }
    }
    Ok(Gif { width: w, height: h, source_width: sw, source_height: sh, loop_count: g.loop_count, total, frames, notes })
}
