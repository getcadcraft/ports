//! cvt2d/psd-read.js (MW.1344) — layered picture files (.psd, version 1; .psb, version 2): our own reader from the file
//! format's published description. All numbers are big-endian. The file is untrusted: every read is bounds checked.
//! Ported from `cadcraft-0.17.0/app/cvt2d/psd-read.js` (PartCraft ships the same file).
//!
//! Differences from the JavaScript, all in how a zip stream is read: `DecompressionStream('deflate')` is the zlib reader of
//! `meshfmt_core` here (header, adler-32, no trailing bytes), output capped at 1 GiB (the JavaScript has no cap); a name
//! made of UTF-16 with a lone surrogate keeps U+FFFD for it.

use crate::js;
use crate::meshfmt_core::inflate_raw;
use crate::pt_output::adler32;

/// The most pixels unpacked in all.
pub const PIXEL_BUDGET: f64 = 120e6;
const ZIP_CAP: usize = 1 << 30;

/// `PsdError(code, detail)`: `code` is `notpsd`, `short`, `unsupported`, `toobig` or `bad`.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdError {
    pub code: String,
    pub detail: String,
}

impl PsdError {
    fn new(code: &str, detail: &str) -> PsdError {
        PsdError { code: code.to_string(), detail: detail.to_string() }
    }
    /// `err.message`: the code, then `: ` and the detail when there is one.
    pub fn message(&self) -> String {
        if self.detail.is_empty() { self.code.clone() } else { format!("{}: {}", self.code, self.detail) }
    }
}

type R<T> = Result<T, PsdError>;

/// The file's blend keys and the names CadCraft keeps.
pub const BLEND_KEYS: [(&str, &str); 28] = [
    ("norm", "normal"),
    ("mul ", "multiply"),
    ("scrn", "screen"),
    ("over", "overlay"),
    ("dark", "darken"),
    ("lite", "lighten"),
    ("diff", "difference"),
    ("smud", "exclusion"),
    ("div ", "color-dodge"),
    ("idiv", "color-burn"),
    ("hLit", "hard-light"),
    ("sLit", "soft-light"),
    ("hue ", "hue"),
    ("sat ", "saturation"),
    ("colr", "color"),
    ("lum ", "luminosity"),
    ("lddg", "linear-dodge"),
    ("lbrn", "linear-burn"),
    ("diss", "dissolve"),
    ("pass", "pass-through"),
    ("dkCl", "darker-color"),
    ("lgCl", "lighter-color"),
    ("vLit", "vivid-light"),
    ("lLit", "linear-light"),
    ("pLit", "pin-light"),
    ("hMix", "hard-mix"),
    ("fsub", "subtract"),
    ("fdiv", "divide"),
];

const WIDE: [&str; 13] = ["LMsk", "Lr16", "Lr32", "Layr", "Mt16", "Mt32", "Mtrn", "Alph", "FMsk", "lnk2", "FEid", "FXid", "PxSD"];
const ADJUST: [&str; 21] = [
    "levl", "curv", "brit", "blnc", "hue ", "hue2", "selc", "thrs", "nvrt", "post", "mixr", "grdm", "phfl", "expA", "vibA", "blwh", "clrL",
    "CgEd", "SoCo", "GdFl", "PtFl",
];
const EFFECT: [&str; 3] = ["lrFX", "lfx2", "lmfx"];

/// Colour channels of each mode (`COLOR_CHANNELS`).
fn color_channels(mode: u16) -> Option<usize> {
    match mode {
        0 | 1 | 2 | 8 => Some(1),
        3 | 7 | 9 => Some(3),
        4 => Some(4),
        _ => None,
    }
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(b: &'a [u8]) -> Cursor<'a> {
        Cursor { b, at: 0 }
    }
    fn need(&self, n: usize) -> R<()> {
        match self.at.checked_add(n) {
            Some(e) if e <= self.b.len() => Ok(()),
            _ => Err(PsdError::new("short", "")),
        }
    }
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        self.need(n)?;
        let s = self.b.get(self.at..self.at + n).ok_or_else(|| PsdError::new("short", ""))?;
        self.at += n;
        Ok(s)
    }
    fn skip(&mut self, n: usize) -> R<()> {
        self.need(n)?;
        self.at += n;
        Ok(())
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> R<u16> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }
    fn i16(&mut self) -> R<i16> {
        let s = self.take(2)?;
        Ok(i16::from_be_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> R<u32> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn i32(&mut self) -> R<i32> {
        let s = self.take(4)?;
        Ok(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    /// A length: 4 bytes, or 8 when `wide`.
    fn len(&mut self, wide: bool) -> R<usize> {
        if !wide {
            return Ok(self.u32()? as usize);
        }
        let (hi, lo) = (u64::from(self.u32()?), u64::from(self.u32()?));
        let n = hi * 4294967296 + lo;
        if n > 9007199254740991 {
            return Err(PsdError::new("bad", "length"));
        }
        usize::try_from(n).map_err(|_| PsdError::new("bad", "length"))
    }
    fn str4(&mut self) -> R<String> {
        Ok(self.take(4)?.iter().map(|b| char::from(*b)).collect())
    }
}

/// zlib (`deflate` of the stream API) to bytes: the header, one deflate stream, the adler-32, nothing after.
fn inflate(bytes: &[u8]) -> R<Vec<u8>> {
    let bad = || PsdError::new("bad", "zip");
    if bytes.len() < 6 {
        return Err(bad());
    }
    let (cmf, flg) = (u32::from(bytes[0]), u32::from(bytes[1]));
    if cmf & 15 != 8 || cmf >> 4 > 7 || (cmf * 256 + flg) % 31 != 0 || flg & 32 != 0 {
        return Err(bad());
    }
    let body = bytes.get(2..).ok_or_else(bad)?;
    let (out, used) = inflate_raw(body, ZIP_CAP).map_err(|_| bad())?;
    let t = body.get(used..).ok_or_else(bad)?;
    if t.len() != 4 || u32::from_be_bytes([t[0], t[1], t[2], t[3]]) != adler32(&out) {
        return Err(bad());
    }
    Ok(out)
}

/// PackBits: `src` into exactly `out`.
pub fn unpack_bits(src: &[u8], out: &mut [u8]) -> R<()> {
    let (mut i, mut o) = (0usize, 0usize);
    while o < out.len() {
        let n = *src.get(i).ok_or_else(|| PsdError::new("short", "packbits"))?;
        i += 1;
        if n < 128 {
            let c = usize::from(n) + 1;
            if i + c > src.len() || o + c > out.len() {
                return Err(PsdError::new("bad", "packbits"));
            }
            out[o..o + c].copy_from_slice(&src[i..i + c]);
            i += c;
            o += c;
        } else if n > 128 {
            let c = 257 - usize::from(n);
            if i >= src.len() || o + c > out.len() {
                return Err(PsdError::new("bad", "packbits"));
            }
            for x in &mut out[o..o + c] {
                *x = src[i];
            }
            i += 1;
            o += c;
        }
    }
    Ok(())
}

fn row_bytes(w: usize, depth: u16) -> usize {
    if depth == 1 { w.div_ceil(8) } else { w * usize::from(depth / 8) }
}

/// Zip with prediction, undone in place (`raw` holds `h` rows of `row_bytes(w, depth)`).
fn unpredict(raw: &mut [u8], w: usize, h: usize, depth: u16) {
    let stride = row_bytes(w, depth);
    for y in 0..h {
        let at = y * stride;
        if depth == 16 {
            let mut prev: u32 = 0;
            for x in 0..w {
                let o = at + 2 * x;
                prev = (prev + ((u32::from(raw[o]) << 8) | u32::from(raw[o + 1]))) & 0xffff;
                raw[o] = (prev >> 8) as u8;
                raw[o + 1] = (prev & 255) as u8;
            }
        } else {
            for x in 1..stride {
                raw[at + x] = raw[at + x].wrapping_add(raw[at + x - 1]);
            }
            if depth == 32 {
                let row: Vec<u8> = raw[at..at + stride].to_vec();
                for x in 0..w {
                    for k in 0..4 {
                        raw[at + 4 * x + k] = row[k * w + x];
                    }
                }
            }
        }
    }
}

/// One channel's data (its 2-byte compression first) to the raw samples of a w x h plane.
fn channel_data(bytes: &[u8], w: usize, h: usize, depth: u16, wide: bool) -> R<Vec<u8>> {
    let mut c = Cursor::new(bytes);
    let stride = row_bytes(w, depth);
    let size = stride.checked_mul(h).ok_or_else(|| PsdError::new("bad", "size"))?;
    if size == 0 {
        return Ok(Vec::new());
    }
    let comp = c.u16()?;
    match comp {
        0 => Ok(c.take(size)?.to_vec()),
        1 => {
            c.need(if wide { 4usize } else { 2 }.saturating_mul(h))?;
            let mut counts = Vec::with_capacity(h);
            for _ in 0..h {
                counts.push(if wide { c.u32()? as usize } else { usize::from(c.u16()?) });
            }
            let mut out: Vec<u8> = Vec::new();
            for n in counts {
                let src = c.take(n)?;
                let at = out.len();
                out.resize(at + stride, 0);
                unpack_bits(src, &mut out[at..])?;
            }
            Ok(out)
        }
        2 | 3 => {
            let mut raw = inflate(bytes.get(2..).unwrap_or(&[]))?;
            if raw.len() < size {
                return Err(PsdError::new("short", "zip"));
            }
            raw.truncate(size);
            if comp == 3 {
                unpredict(&mut raw, w, h, depth);
            }
            Ok(raw)
        }
        _ => Err(PsdError::new("unsupported", &format!("compression {comp}"))),
    }
}

/// A plane of samples to 8-bit values. `gamma`: a 32-bit colour channel (linear light).
fn to8(raw: &[u8], n: usize, w: usize, depth: u16, gamma: bool) -> Vec<u8> {
    let g = |i: usize| raw.get(i).copied().unwrap_or(0);
    match depth {
        8 => raw.to_vec(),
        16 => (0..n).map(|i| g(2 * i)).collect(),
        32 => (0..n)
            .map(|i| {
                let x = f32::from_be_bytes([g(4 * i), g(4 * i + 1), g(4 * i + 2), g(4 * i + 3)]);
                let x = if x > 0.0 { f64::from(x.min(1.0)) } else { 0.0 };
                js::round((if gamma { x.powf(1.0 / 2.2) } else { x }) * 255.0) as u8
            })
            .collect(),
        _ => {
            let stride = w.div_ceil(8); // 1 bit: a set bit is black
            (0..n)
                .map(|i| {
                    let (x, y) = if w == 0 { (0, 0) } else { (i % w, i / w) };
                    if (g(y * stride + (x >> 3)) >> (7 - (x & 7))) & 1 == 1 { 0 } else { 255 }
                })
                .collect()
        }
    }
}

fn lab_to_rgb(l8: u8, a8: u8, b8: u8) -> [u8; 3] {
    let l = f64::from(l8) * 100.0 / 255.0;
    let (a, b) = (f64::from(a8) - 128.0, f64::from(b8) - 128.0);
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |f: f64| if f > 6.0 / 29.0 { f * f * f } else { 3.0 * (6.0f64 / 29.0).powi(2) * (f - 4.0 / 29.0) };
    let (x, y, z) = (0.96422 * inv(fx), inv(fy), 0.82521 * inv(fz));
    let lin = [
        3.1338561 * x - 1.6168667 * y - 0.4906146 * z,
        -0.9787684 * x + 1.9161415 * y + 0.033454 * z,
        0.0719453 * x - 0.2289914 * y + 1.4052427 * z,
    ];
    lin.map(|c| js::round(255.0 * (if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0)) as u8)
}

/// Channel planes (8 bit) to RGBA. `ch` = the colour planes in order (a missing one is zero), `alpha` a plane or none.
fn to_rgba(mode: u16, n: usize, ch: &[Option<Vec<u8>>], alpha: Option<&[u8]>, palette: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(n.saturating_mul(4));
    let at = |k: usize, i: usize| ch.get(k).and_then(|p| p.as_ref()).map(|p| p.get(i).copied().unwrap_or(0));
    let pal = |o: usize| palette.and_then(|p| p.get(o)).copied().unwrap_or(0);
    for i in 0..n {
        let c0 = at(0, i).unwrap_or(0);
        let (r, g, b);
        if mode == 3 || mode == 7 {
            r = c0;
            g = at(1, i).unwrap_or(r);
            b = at(2, i).unwrap_or(r);
        } else if mode == 4 {
            let k = f64::from(at(3, i).unwrap_or(255));
            let f = |v: u8| js::round(f64::from(v) * k / 255.0) as u8;
            r = f(c0);
            g = f(at(1, i).unwrap_or(0));
            b = f(at(2, i).unwrap_or(0));
        } else if mode == 2 {
            let p = usize::from(c0);
            r = pal(p);
            g = pal(256 + p);
            b = pal(512 + p);
        } else if mode == 9 {
            [r, g, b] = lab_to_rgb(c0, at(1, i).unwrap_or(0), at(2, i).unwrap_or(0));
        } else {
            r = c0;
            g = c0;
            b = c0;
        }
        out.extend([r, g, b, alpha.map_or(255, |a| a.get(i).copied().unwrap_or(0))]);
    }
    out
}

/// The additional-information blocks from `c.at` to `end`: `f(key, data)`.
fn blocks(c: &mut Cursor, end: usize, wide: bool, f: &mut dyn FnMut(&str, &[u8]) -> R<()>) -> R<()> {
    while c.at + 12 <= end {
        let sig = &c.b[c.at..c.at + 4];
        if sig != b"8BIM" && sig != b"8B64" {
            c.at += 1; // padding between blocks
            continue;
        }
        c.at += 4;
        let key = c.str4()?;
        let n = c.len(wide && WIDE.contains(&key.as_str()))?;
        if c.at.checked_add(n).is_none_or(|e| e > end) {
            return Err(PsdError::new("short", &key));
        }
        let d = c.take(n)?;
        f(&key, d)?;
        if n & 1 == 1 && c.at < end {
            c.at += 1;
        }
    }
    Ok(())
}

fn unicode_name(d: &[u8]) -> Option<String> {
    if d.len() < 4 {
        return None;
    }
    let n = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as usize;
    if n.checked_mul(2)?.checked_add(4)? > d.len() {
        return None;
    }
    let units: Vec<u16> = (0..n).map(|i| u16::from_be_bytes([d[4 + 2 * i], d[5 + 2 * i]])).filter(|u| *u != 0).collect();
    Some(String::from_utf16_lossy(&units))
}

/// A layer mask rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub top: i32,
    pub left: i32,
    pub bottom: i32,
    pub right: i32,
    pub def: u8,
    pub disabled: bool,
}

#[derive(Clone, Debug)]
struct Channel {
    id: i16,
    n: usize,
    data: Vec<u8>,
}

#[derive(Clone, Debug)]
struct Record {
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    channels: Vec<Channel>,
    key: String,
    opacity: u8,
    clipping: bool,
    hidden: bool,
    mask: Option<Mask>,
    name: String,
    section: u32,
    adjust: Vec<String>,
    effects: Vec<String>,
}

/// The layer records and their channel data (a layer info block without its length).
fn layer_records(c: &mut Cursor, end: usize, wide: bool) -> R<(Vec<Record>, bool)> {
    if c.at + 2 > end {
        return Ok((Vec::new(), false));
    }
    let count = c.i16()?;
    let mut records = Vec::new();
    for _ in 0..i32::from(count).unsigned_abs() {
        let (top, left, bottom, right) = (c.i32()?, c.i32()?, c.i32()?, c.i32()?);
        let nch = c.u16()?;
        if nch > 64 {
            return Err(PsdError::new("bad", "channels"));
        }
        let mut channels = Vec::new();
        for _ in 0..nch {
            let id = c.i16()?;
            channels.push(Channel { id, n: c.len(wide)?, data: Vec::new() });
        }
        if c.str4()? != "8BIM" {
            return Err(PsdError::new("bad", "layer"));
        }
        let key = c.str4()?;
        let (opacity, clipping, flags) = (c.u8()?, c.u8()?, c.u8()?);
        c.u8()?;
        let extra = c.u32()? as usize;
        let stop = c.at + extra;
        if stop > end {
            return Err(PsdError::new("short", "layer"));
        }
        let mut mask = None;
        let ml = c.u32()? as usize;
        if ml != 0 {
            let at = c.at;
            if ml >= 18 {
                let (mt, mleft, mb, mr) = (c.i32()?, c.i32()?, c.i32()?, c.i32()?);
                let (def, mf) = (c.u8()?, c.u8()?);
                mask = Some(Mask { top: mt, left: mleft, bottom: mb, right: mr, def, disabled: mf & 2 != 0 });
            }
            c.at = at;
            c.skip(ml)?;
        }
        let br = c.u32()? as usize;
        c.skip(br)?; // blending ranges
        let nlen = usize::from(c.u8()?);
        let raw = c.take(nlen)?;
        c.skip((4 - ((nlen + 1) % 4)) % 4)?;
        let name = match std::str::from_utf8(raw) {
            Ok(s) => s.to_string(),
            Err(_) => raw.iter().map(|x| char::from(*x)).collect(),
        };
        let mut rec = Record {
            top,
            left,
            bottom,
            right,
            channels,
            key,
            opacity,
            clipping: clipping != 0,
            hidden: flags & 2 != 0,
            mask,
            name,
            section: 0,
            adjust: Vec::new(),
            effects: Vec::new(),
        };
        blocks(c, stop, wide, &mut |k, d| {
            if k == "luni" {
                if let Some(n) = unicode_name(d) {
                    rec.name = n;
                }
            } else if (k == "lsct" || k == "lsdk") && d.len() >= 4 {
                rec.section = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
            } else if ADJUST.contains(&k) {
                rec.adjust.push(k.to_string());
            } else if EFFECT.contains(&k) {
                rec.effects.push(k.to_string());
            }
            Ok(())
        })?;
        c.at = stop;
        records.push(rec);
    }
    for rec in &mut records {
        for ch in &mut rec.channels {
            if c.at.checked_add(ch.n).is_none_or(|e| e > end) {
                return Err(PsdError::new("short", "pixels"));
            }
            ch.data = c.take(ch.n)?.to_vec();
        }
    }
    Ok((records, count < 0))
}

/// The options of `readPsd` (the JavaScript's defaults in `Default`).
#[derive(Clone, Debug)]
pub struct PsdOpts {
    pub budget: f64,
    pub merged: bool,
    pub layers: bool,
}

impl Default for PsdOpts {
    fn default() -> Self {
        PsdOpts { budget: PIXEL_BUDGET, merged: true, layers: true }
    }
}

/// One layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    pub rgba: Option<Vec<u8>>,
    pub opacity: f64,
    pub blend: String,
    pub visible: bool,
    pub group_path: Vec<String>,
}

/// The flattened picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// What the file held that this reader does not use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Adjustment keys and how many (in the order first met).
    pub adjustments: Vec<(String, u32)>,
    pub effects: Vec<(String, u32)>,
    pub empty: u32,
    pub masks: u32,
    pub clipped: u32,
    pub group_settings: u32,
    pub no_merged: bool,
}

/// What `readPsd` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Psd {
    pub version: u16,
    pub width: usize,
    pub height: usize,
    pub depth: u16,
    pub mode: u16,
    pub dpi: f64,
    pub layers: Vec<Layer>,
    pub merged: Option<Merged>,
    pub report: Report,
}

fn count_up(list: &mut Vec<(String, u32)>, k: &str) {
    match list.iter_mut().find(|(n, _)| n == k) {
        Some(e) => e.1 += 1,
        None => list.push((k.to_string(), 1)),
    }
}

/// `readPsd(input, { budget, merged, layers })`.
pub fn read_psd(b: &[u8], o: &PsdOpts) -> R<Psd> {
    let mut c = Cursor::new(b);
    if b.len() < 4 || c.str4()? != "8BPS" {
        return Err(PsdError::new("notpsd", ""));
    }
    let version = c.u16()?;
    if version != 1 && version != 2 {
        return Err(PsdError::new("unsupported", &format!("version {version}")));
    }
    let wide = version == 2;
    c.skip(6)?;
    let channels = usize::from(c.u16()?);
    let (height, width) = (c.u32()? as usize, c.u32()? as usize);
    let (depth, mode) = (c.u16()?, c.u16()?);
    let side = if wide { 300000 } else { 30000 };
    if !(1..=56).contains(&channels) || width == 0 || height == 0 || width > side || height > side {
        return Err(PsdError::new("bad", "header"));
    }
    let nc = match color_channels(mode) {
        Some(nc) if [1, 8, 16, 32].contains(&depth) => nc,
        _ => return Err(PsdError::new("unsupported", &format!("depth {depth}, mode {mode}"))),
    };
    let md = c.u32()? as usize;
    let mode_data = c.take(md)?;
    let mut palette = None;
    if mode == 2 {
        if mode_data.len() < 768 {
            return Err(PsdError::new("bad", "palette"));
        }
        palette = Some(mode_data);
    }

    // image resources: only the resolution (1005) is read
    let mut dpi = 72.0;
    let res_len = c.u32()? as usize;
    let res_end = c.at + res_len;
    if res_end > b.len() {
        return Err(PsdError::new("short", "resources"));
    }
    while c.at + 12 <= res_end {
        if c.str4()? != "8BIM" {
            break;
        }
        let id = c.u16()?;
        let nlen = usize::from(c.u8()?);
        c.skip(nlen + ((nlen + 1) & 1))?;
        let size = c.u32()? as usize;
        let data = c.take(size)?;
        if size & 1 == 1 && c.at < res_end {
            c.skip(1)?;
        }
        if id == 1005 && data.len() >= 4 {
            let v = f64::from(u32::from_be_bytes([data[0], data[1], data[2], data[3]])) / 65536.0;
            if v > 0.0 {
                dpi = v;
            }
        }
    }
    c.at = res_end;

    // layers
    let lm_len = c.len(wide)?;
    let lm_end = c.at.checked_add(lm_len).ok_or_else(|| PsdError::new("short", "layers"))?;
    if lm_end > b.len() {
        return Err(PsdError::new("short", "layers"));
    }
    let mut info: (Vec<Record>, bool) = (Vec::new(), false);
    if lm_len != 0 {
        let li_len = c.len(wide)?;
        let li_end = c.at.checked_add(li_len).ok_or_else(|| PsdError::new("short", "layers"))?;
        if li_end > lm_end {
            return Err(PsdError::new("short", "layers"));
        }
        if li_len != 0 {
            info = layer_records(&mut c, li_end, wide)?;
        }
        c.at = li_end;
        if c.at + 4 <= lm_end {
            let gm = c.u32()? as usize;
            c.skip(gm.min(lm_end - c.at))?;
        }
        let mut found: Option<(Vec<Record>, bool)> = None;
        blocks(&mut c, lm_end, wide, &mut |key, data| {
            if matches!(key, "Lr16" | "Lr32" | "Layr") && info.0.is_empty() && found.is_none() && !data.is_empty() {
                // 16 and 32 bit files keep the layers here
                let mut inner = Cursor::new(data);
                found = Some(layer_records(&mut inner, data.len(), wide)?);
            }
            Ok(())
        })?;
        if let Some(f) = found {
            info = f;
        }
    }
    c.at = lm_end;

    let mut report = Report::default();
    let mut spent = 0.0;
    let mut spend = |n: f64| -> R<()> {
        spent += n;
        if spent > o.budget { Err(PsdError::new("toobig", &js::num_str(js::round(o.budget / 1e6)))) } else { Ok(()) }
    };

    // groups: the records run bottom first, so a group's end marker (3) comes before its layers and the folder record after them
    let mut stack: Vec<Vec<Layer>> = vec![Vec::new()];
    for rec in &info.0 {
        if rec.section == 3 {
            stack.push(Vec::new());
            continue;
        }
        if rec.section == 1 || rec.section == 2 {
            let mut inside = if stack.len() > 1 { stack.pop().unwrap_or_default() } else { Vec::new() };
            for l in &mut inside {
                l.group_path.insert(0, rec.name.clone());
                if rec.hidden {
                    l.visible = false; // a hidden group hides its layers
                }
                if rec.opacity < 255 {
                    l.opacity = js::round(l.opacity * f64::from(rec.opacity) / 255.0);
                }
            }
            if rec.opacity < 255 || (rec.key != "pass" && rec.key != "norm") {
                report.group_settings += 1;
            }
            if let Some(top) = stack.last_mut() {
                top.extend(inside);
            }
            continue;
        }
        for k in &rec.adjust {
            count_up(&mut report.adjustments, k);
        }
        for k in &rec.effects {
            count_up(&mut report.effects, k);
        }
        let (wi, hi) = (i64::from(rec.right) - i64::from(rec.left), i64::from(rec.bottom) - i64::from(rec.top));
        if wi <= 0 || hi <= 0 {
            report.empty += 1;
            continue;
        }
        if wi > 300000 || hi > 300000 {
            return Err(PsdError::new("bad", "layer-size"));
        }
        let (w, h) = (wi as usize, hi as usize);
        if rec.clipping {
            report.clipped += 1;
        }
        let blend = BLEND_KEYS.iter().find(|(k, _)| *k == rec.key).map_or_else(|| rec.key.trim().to_string(), |(_, v)| (*v).to_string());
        let mut layer = Layer {
            name: rec.name.clone(),
            left: rec.left,
            top: rec.top,
            width: w,
            height: h,
            rgba: None,
            opacity: f64::from(rec.opacity),
            blend,
            visible: !rec.hidden,
            group_path: Vec::new(),
        };
        if !o.layers {
            if let Some(top) = stack.last_mut() {
                top.push(layer);
            }
            continue;
        }
        spend((w * h) as f64)?;
        let n = w * h;
        let mut planes: Vec<Option<Vec<u8>>> = vec![None; 4];
        let mut alpha: Option<Vec<u8>> = None;
        struct MaskPlane {
            m: Mask,
            w: i64,
            h: i64,
            data: Option<Vec<u8>>,
        }
        let mut mask_plane: Option<MaskPlane> = None;
        for ch in &rec.channels {
            if (0..4).contains(&ch.id) {
                let p = to8(&channel_data(&ch.data, w, h, depth, wide)?, n, w, depth, true);
                planes[ch.id as usize] = Some(p);
            } else if ch.id == -1 {
                alpha = Some(to8(&channel_data(&ch.data, w, h, depth, wide)?, n, w, depth, false));
            } else if ch.id == -2 {
                if let Some(m) = rec.mask.as_ref().filter(|m| !m.disabled) {
                    let (mw, mh) = (i64::from(m.right) - i64::from(m.left), i64::from(m.bottom) - i64::from(m.top));
                    if mw > 0 && mh > 0 {
                        spend((mw as f64) * (mh as f64))?;
                        let (mwu, mhu) = (mw as usize, mh as usize);
                        let data = to8(&channel_data(&ch.data, mwu, mhu, depth, wide)?, mwu * mhu, mwu, depth, false);
                        mask_plane = Some(MaskPlane { m: m.clone(), w: mw, h: mh, data: Some(data) });
                    } else {
                        mask_plane = Some(MaskPlane { m: m.clone(), w: 0, h: 0, data: None });
                    }
                }
            }
        }
        if let Some(mp) = mask_plane {
            // the layer's mask cuts its transparency, as it looks
            report.masks += 1;
            let mut a: Vec<u8> = alpha.clone().unwrap_or_else(|| vec![255; n]);
            for y in 0..h {
                for x in 0..w {
                    let mx = x as i64 + i64::from(rec.left) - i64::from(mp.m.left);
                    let my = y as i64 + i64::from(rec.top) - i64::from(mp.m.top);
                    let m = if mx >= 0 && my >= 0 && mx < mp.w && my < mp.h {
                        mp.data.as_ref().and_then(|d| d.get((my * mp.w + mx) as usize)).copied().unwrap_or(0)
                    } else {
                        mp.m.def
                    };
                    if m != 255 {
                        if let Some(v) = a.get_mut(y * w + x) {
                            *v = js::round(f64::from(*v) * f64::from(m) / 255.0) as u8;
                        }
                    }
                }
            }
            alpha = Some(a);
        }
        layer.rgba = Some(to_rgba(mode, n, &planes, alpha.as_deref(), palette));
        if let Some(top) = stack.last_mut() {
            top.push(layer);
        }
    }
    let layers: Vec<Layer> = stack.into_iter().flatten().collect();

    // the flattened picture
    let mut merged = None;
    let npx = (width as f64) * (height as f64);
    if o.merged && c.at + 2 <= b.len() && npx <= o.budget {
        let n = width * height;
        let comp = c.u16()?;
        let stride = row_bytes(width, depth);
        let size = stride * height;
        let has_alpha = info.1 && channels > nc;
        let used = channels.min(nc + usize::from(has_alpha));
        let mut planes: Vec<Vec<u8>> = Vec::new();
        match comp {
            0 => {
                for _ in 0..used {
                    c.at = c.at.min(b.len());
                    planes.push(c.take(size)?.to_vec());
                }
            }
            1 => {
                let k = height * channels;
                c.need(if wide { 4usize } else { 2 }.saturating_mul(k))?;
                let mut counts = Vec::with_capacity(k);
                for _ in 0..k {
                    counts.push(if wide { c.u32()? as usize } else { usize::from(c.u16()?) });
                }
                for k in 0..used {
                    let mut out: Vec<u8> = Vec::new();
                    for y in 0..height {
                        let src = c.take(counts.get(k * height + y).copied().unwrap_or(0))?;
                        let at = out.len();
                        out.resize(at + stride, 0);
                        unpack_bits(src, &mut out[at..])?;
                    }
                    planes.push(out);
                }
            }
            2 | 3 => {
                let raw = inflate(&b[c.at..])?;
                if raw.len() < size * used {
                    return Err(PsdError::new("short", "merged"));
                }
                for k in 0..used {
                    let mut p = raw[k * size..(k + 1) * size].to_vec();
                    if comp == 3 {
                        unpredict(&mut p, width, height, depth);
                    }
                    planes.push(p);
                }
            }
            _ => return Err(PsdError::new("unsupported", &format!("compression {comp}"))),
        }
        let p8: Vec<Option<Vec<u8>>> = planes.iter().enumerate().map(|(k, p)| Some(to8(p, n, width, depth, k < nc))).collect();
        let colour: Vec<Option<Vec<u8>>> = p8.iter().take(nc).cloned().collect();
        let alpha = if has_alpha { p8.get(nc).and_then(|p| p.as_deref()) } else { None };
        merged = Some(Merged { width, height, rgba: to_rgba(mode, n, &colour, alpha, palette) });
    } else {
        report.no_merged = true;
    }
    // the flattened picture ends the file: a file cut before it is not whole, even when every layer came through
    if o.merged && merged.is_none() && npx <= o.budget {
        return Err(PsdError::new("short", "merged"));
    }
    if layers.is_empty() && merged.is_none() {
        if npx > o.budget {
            return Err(PsdError::new("toobig", &js::num_str(js::round(o.budget / 1e6))));
        }
        if o.merged {
            return Err(PsdError::new("short", "merged"));
        }
    }
    Ok(Psd { version, width, height, depth, mode, dpi, layers, merged, report })
}
