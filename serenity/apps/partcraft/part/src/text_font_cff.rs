//! text-font-cff.js — letter outlines of an OpenType font with PostScript (CFF) outlines (0.15 MW.708). Our own reader, from the
//! published specifications: the OpenType `sfnt` tables, Adobe Technical Note 5176 (the Compact Font Format) and 5177 (the Type 2
//! charstring format). Name-keyed and CID-keyed fonts, local and global subroutines, hint masks, the flex operators, the
//! arithmetic operators and the old accented-character form of `endchar`.
//!
//! * [`sfnt_tables`]: tag → (offset, length); a [`CffError`] with code `kind` for anything that is not one TrueType or OpenType font.
//! * [`read_cff`] → [`CffFont`]: `units_per_em`, `glyph(cp)`, `advance(gid)`, `table(tag)`, `contours(gid, tol)`.
//!
//! `contours` gives closed polylines in font units, y up, curves flattened to `tol`, wound the TrueType way. Every read of the
//! file is checked and each glyph has a ceiling on work and points.
//!
//! Differences from the JS on damaged files only: a read outside the data that the JS turns into `undefined` is read as 0 in an
//! index count, a dictionary operand and a charset, as there; an index whose size byte is missing, or whose offset array is not
//! all inside the data, is a `damaged` error (the JS would carry `NaN` offsets on).

use std::collections::HashMap;
use std::sync::OnceLock;

const MAX_DEPTH: usize = 10;
const MAX_STEPS: usize = 200_000;
const MAX_GLYPH_POINTS: usize = 40_000;
const MAX_STACK: usize = 513;

/// A reader error: `code` is `kind`, `cff2` or `damaged` (as the JS's `error.code`); `what` is the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CffError {
    pub code: String,
    pub what: String,
}

impl std::fmt::Display for CffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.what)
    }
}

fn fail(code: &str, what: &str) -> CffError {
    CffError { code: code.to_string(), what: if what.is_empty() { code.to_string() } else { what.to_string() } }
}
fn damaged(what: &str) -> CffError {
    fail("damaged", what)
}
fn range_err() -> CffError {
    damaged("Offset is outside the bounds of the DataView")
}

type R<T> = Result<T, CffError>;

// ---------------------------------------------------------------- byte reads

fn byte(b: &[u8], i: usize) -> R<u8> {
    b.get(i).copied().ok_or_else(range_err)
}
fn u16at(b: &[u8], i: usize) -> R<u32> {
    let a = b.get(i..i.checked_add(2).ok_or_else(range_err)?).ok_or_else(range_err)?;
    Ok(u32::from(u16::from_be_bytes([a[0], a[1]])))
}
fn i16at(b: &[u8], i: usize) -> R<i32> {
    let a = b.get(i..i.checked_add(2).ok_or_else(range_err)?).ok_or_else(range_err)?;
    Ok(i32::from(i16::from_be_bytes([a[0], a[1]])))
}
fn u32at(b: &[u8], i: usize) -> R<u32> {
    let a = b.get(i..i.checked_add(4).ok_or_else(range_err)?).ok_or_else(range_err)?;
    Ok(u32::from_be_bytes([a[0], a[1], a[2], a[3]]))
}
/// `b[i]` as the JS reads a typed array: outside the data it is `undefined`, which a shift or `|` turns into 0.
fn at0(b: &[u8], i: usize) -> u32 {
    b.get(i).map_or(0, |v| u32::from(*v))
}
fn us(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}
fn truthy(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
fn or0(x: f64) -> f64 {
    if truthy(x) { x } else { 0.0 }
}
/// A dictionary number as an offset: whole and not negative, else the font is damaged.
fn whole(x: f64) -> R<usize> {
    if x.is_finite() && x >= 0.0 && x.fract() == 0.0 && x < 4.0e9 { Ok(x as usize) } else { Err(damaged("offset")) }
}

// ---------------------------------------------------------------- the sfnt directory

/// The table directory of one TrueType or OpenType font (`'true'`, `0x00010000`, `'OTTO'`; collections and web fonts are not read).
pub fn sfnt_tables(b: &[u8]) -> R<HashMap<String, (usize, usize)>> {
    if b.len() < 12 {
        return Err(fail("kind", ""));
    }
    let ver = u32at(b, 0)?;
    if ver != 0x0001_0000 && ver != 0x7472_7565 && ver != 0x4f54_544f {
        return Err(fail("kind", ""));
    }
    let n = us(u16at(b, 4)?);
    let mut tables = HashMap::new();
    if 12 + 16 * n > b.len() {
        return Err(damaged("table directory"));
    }
    for i in 0..n {
        let at = 12 + 16 * i;
        let tag: String = b[at..at + 4].iter().map(|c| char::from(*c)).collect();
        let off = us(u32at(b, at + 8)?);
        let len = us(u32at(b, at + 12)?);
        if off.saturating_add(len) > b.len() {
            return Err(damaged(&format!("table {tag}")));
        }
        tables.insert(tag, (off, len));
    }
    Ok(tables)
}

/// cmap: the full-range Unicode subtable (format 12), else the BMP one (format 4). Code point → glyph id.
fn read_cmap(b: &[u8]) -> R<HashMap<u32, u64>> {
    struct Sub {
        p: u32,
        e: u32,
        off: usize,
        fmt: u32,
    }
    let mut subs = Vec::new();
    for i in 0..us(u16at(b, 2)?) {
        let p = u16at(b, 4 + 8 * i)?;
        let e = u16at(b, 6 + 8 * i)?;
        let off = us(u32at(b, 8 + 8 * i)?);
        subs.push(Sub { p, e, off, fmt: u16at(b, off)? });
    }
    let rank = |s: &Sub| {
        if s.fmt == 12 && (s.p == 3 || s.p == 0) {
            0
        } else if s.fmt == 4 && s.p == 3 && s.e == 1 {
            1
        } else if s.fmt == 4 && s.p == 0 {
            2
        } else {
            9
        }
    };
    let mut ok: Vec<&Sub> = subs.iter().filter(|s| rank(s) < 9).collect();
    ok.sort_by_key(|s| rank(s));
    let s = ok.first().ok_or_else(|| damaged("no Unicode cmap"))?;
    let mut map = HashMap::new();
    if s.fmt == 12 {
        let mut total = 0u64;
        for i in 0..us(u32at(b, s.off + 12)?) {
            let g = s.off + 16 + 12 * i;
            let a = u64::from(u32at(b, g)?);
            let z = u64::from(u32at(b, g + 4)?);
            let gid = u64::from(u32at(b, g + 8)?);
            let mut c = a;
            while c <= z && c <= 0x10ffff {
                map.insert(c as u32, gid + (c - a));
                total += 1;
                if total > 0x11_0000 {
                    return Err(damaged("cmap"));
                }
                c += 1;
            }
        }
        return Ok(map);
    }
    let seg_x2 = us(u16at(b, s.off + 6)?);
    let ends = s.off + 14;
    let starts = ends + seg_x2 + 2;
    let deltas = starts + seg_x2;
    let ranges = deltas + seg_x2;
    let mut total = 0u32;
    let mut k = 0;
    while 2 * k < seg_x2 {
        let end = u16at(b, ends + 2 * k)?;
        let start = u16at(b, starts + 2 * k)?;
        let delta = i64::from(i16at(b, deltas + 2 * k)?);
        let ro = us(u16at(b, ranges + 2 * k)?);
        let mut c = start;
        while c <= end && c != 0xffff {
            total += 1;
            if total > 0x20000 {
                return Err(damaged("cmap"));
            }
            let gid = if ro == 0 {
                (i64::from(c) + delta) & 0xffff
            } else {
                let gi = i64::from(u16at(b, ranges + 2 * k + ro + 2 * us(c - start))?);
                if gi != 0 { (gi + delta) & 0xffff } else { 0 }
            };
            if gid != 0 {
                map.insert(c, gid as u64);
            }
            c += 1;
        }
        k += 1;
    }
    Ok(map)
}

// ---------------------------------------------------------------- CFF containers

/// An INDEX at `at` (a whole number, possibly outside the data: the JS reads `undefined` there, which counts as zero items):
/// item ranges (absolute in `b`) and the offset after it.
fn read_index(b: &[u8], at: i64) -> R<(Vec<(usize, usize)>, i64)> {
    let len = i64::try_from(b.len()).unwrap_or(i64::MAX);
    if at.saturating_add(2) > len {
        return Err(damaged("index"));
    }
    let rd = |i: i64| usize::try_from(i).map_or(0, |i| at0(b, i));
    let count = us((rd(at) << 8) | rd(at.saturating_add(1)));
    if count == 0 {
        return Ok((Vec::new(), at + 2));
    }
    let size = us(rd(at + 2));
    if !(1..=4).contains(&size) {
        return Err(damaged("index"));
    }
    let count_i = i64::try_from(count).unwrap_or(0);
    let size_i = i64::try_from(size).unwrap_or(0);
    if at + 3 + (count_i + 1) * size_i > len {
        return Err(damaged("index"));
    }
    let offset = |i: usize| -> i64 {
        let mut n = 0i64;
        for k in 0..size {
            n = n * 256 + i64::from(rd(at + 3 + i64::try_from(i * size + k).unwrap_or(0)));
        }
        n
    };
    let base = at + 3 + (count_i + 1) * size_i - 1;
    let mut items = Vec::with_capacity(count);
    for i in 0..count {
        let a = base + offset(i);
        let z = base + offset(i + 1);
        if z < a || z > len {
            return Err(damaged("index data"));
        }
        // a start before the data cannot be (the item would be `undefined` bytes); the JS slices from 0 then
        items.push((usize::try_from(a.max(0)).unwrap_or(0), usize::try_from(z.max(0)).unwrap_or(0)));
    }
    Ok((items, base + offset(count)))
}

/// A dictionary number as the place of an INDEX: a whole number, else the JS reads `undefined` and finds no items.
fn index_at(x: f64) -> Option<i64> {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 1.0e12 { Some(x as i64) } else { None }
}
/// An INDEX named by a dictionary number.
fn index_of(b: &[u8], x: f64) -> R<Vec<(usize, usize)>> {
    match index_at(x) {
        Some(at) => Ok(read_index(b, at)?.0),
        None => Ok(Vec::new()),
    }
}

/// A DICT → operator → numbers; two-byte operators are 1200 + the second byte.
fn read_dict(d: &[u8]) -> R<HashMap<i64, Vec<f64>>> {
    let mut out = HashMap::new();
    let mut args: Vec<f64> = Vec::new();
    let mut p = 0usize;
    let nb = |p: usize| d.get(p).map_or(f64::NAN, |v| f64::from(*v));
    while p < d.len() {
        let c = d[p];
        p += 1;
        if c <= 21 {
            let op = if c == 12 {
                let v = d.get(p).map_or(-1, |v| 1200 + i64::from(*v));
                p += 1;
                v
            } else {
                i64::from(c)
            };
            out.insert(op, std::mem::take(&mut args));
        } else if c == 28 {
            let v = ((at0(d, p) << 24) | (at0(d, p + 1) << 16)) as i32 >> 16;
            args.push(f64::from(v));
            p += 2;
        } else if c == 29 {
            let v = ((at0(d, p) << 24) | (at0(d, p + 1) << 16) | (at0(d, p + 2) << 8) | at0(d, p + 3)) as i32;
            args.push(f64::from(v));
            p += 4;
        } else if c == 30 {
            let mut s = String::new();
            let mut done = false;
            while !done && p < d.len() {
                let by = d[p];
                p += 1;
                for n in [by >> 4, by & 15] {
                    match n {
                        15 => {
                            done = true;
                            break;
                        }
                        0..=9 => s.push(char::from(b'0' + n)),
                        10 => s.push('.'),
                        11 => s.push('E'),
                        12 => s.push_str("E-"),
                        14 => s.push('-'),
                        _ => {}
                    }
                }
            }
            args.push(if s.is_empty() { 0.0 } else { s.parse::<f64>().unwrap_or(f64::NAN) });
        } else if (32..=246).contains(&c) {
            args.push(f64::from(c) - 139.0);
        } else if (247..=250).contains(&c) {
            args.push(f64::from(c - 247) * 256.0 + nb(p) + 108.0);
            p += 1;
        } else if (251..=254).contains(&c) {
            args.push(-f64::from(c - 251) * 256.0 - nb(p) - 108.0);
            p += 1;
        } else {
            return Err(damaged("dict"));
        }
        if args.len() > 48 {
            return Err(damaged("dict"));
        }
    }
    Ok(out)
}

fn first(d: &HashMap<i64, Vec<f64>>, op: i64) -> Option<f64> {
    d.get(&op).and_then(|v| v.first().copied())
}

/// The private DICT named by a font's [size, offset] pair: its local subroutines.
fn local_subrs(cff: &[u8], pair: Option<&Vec<f64>>) -> R<Vec<(usize, usize)>> {
    let Some(pair) = pair else { return Ok(Vec::new()) };
    let (size, off) = (pair.first().copied().unwrap_or(f64::NAN), pair.get(1).copied().unwrap_or(f64::NAN));
    if off < 0.0 || size < 0.0 || off + size > cff.len() as f64 {
        return Err(damaged("private dict"));
    }
    let toint = |x: f64| if x.is_nan() { 0 } else { x.trunc() as usize };
    let (begin, end) = (toint(off).min(cff.len()), toint(off + size).min(cff.len()));
    let d = read_dict(if begin <= end { &cff[begin..end] } else { &[] })?;
    match first(&d, 19) {
        None => Ok(Vec::new()),
        Some(at) => match index_at(off + at) {
            Some(i) => Ok(read_index(cff, i)?.0),
            None => Ok(Vec::new()),
        },
    }
}

const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
fn times(a: &[f64], b: &[f64]) -> [f64; 6] {
    let g = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(f64::NAN);
    [
        g(a, 0) * g(b, 0) + g(a, 1) * g(b, 2),
        g(a, 0) * g(b, 1) + g(a, 1) * g(b, 3),
        g(a, 2) * g(b, 0) + g(a, 3) * g(b, 2),
        g(a, 2) * g(b, 1) + g(a, 3) * g(b, 3),
        g(a, 4) * g(b, 0) + g(a, 5) * g(b, 2) + g(b, 4),
        g(a, 4) * g(b, 1) + g(a, 5) * g(b, 3) + g(b, 5),
    ]
}

/// Standard Encoding → string ids, for the accented-character form of endchar (CFF appendices B and C).
fn standard_sid(code: f64) -> i64 {
    if (32.0..=126.0).contains(&code) {
        return code as i64 - 31;
    }
    const HIGH: [i64; 54] = [
        161, 162, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 174, 175, 177, 178, 179, 180, 182, 183, 184, 185, 186, 187, 188,
        189, 191, 193, 194, 195, 196, 197, 198, 199, 200, 202, 203, 205, 206, 207, 208, 225, 227, 232, 233, 234, 235, 241, 245, 248, 249,
        250, 251,
    ];
    if code.fract() != 0.0 || !code.is_finite() {
        return 0;
    }
    HIGH.iter().position(|h| *h as f64 == code).map_or(0, |i| 96 + i as i64)
}

/// The charset: string id → glyph id. Predefined charsets (offsets 0 to 2) list the ids in order.
fn read_charset(cff: &[u8], at: f64, n_glyphs: usize) -> HashMap<i64, usize> {
    let mut map = HashMap::new();
    map.insert(0, 0);
    if at <= 2.0 {
        for g in 1..n_glyphs {
            map.insert(g as i64, g);
        }
        return map;
    }
    if at.fract() != 0.0 || !at.is_finite() || at > 4.0e9 {
        return map;
    }
    let at = at as usize;
    let fmt = cff.get(at).copied();
    let mut p = at + 1;
    let mut g = 1usize;
    let u16r = |p: &mut usize| {
        let v = (at0(cff, *p) << 8) | at0(cff, *p + 1);
        *p += 2;
        v
    };
    while g < n_glyphs && p < cff.len() {
        let first = i64::from(u16r(&mut p));
        let left = match fmt {
            Some(0) => 0,
            Some(1) => {
                let v = at0(cff, p);
                p += 1;
                v
            }
            _ => u16r(&mut p),
        };
        let mut k = 0;
        while k <= left && g < n_glyphs {
            map.insert(first + i64::from(k), g);
            g += 1;
            k += 1;
        }
    }
    map
}

/// CID-keyed fonts: which font dictionary each glyph uses.
fn read_fd_select(cff: &[u8], at: f64, n_glyphs: usize) -> R<Vec<u8>> {
    // `cff[at]` of a place that is not a whole number inside the data is `undefined`: not a format
    let Ok(at) = whole(at) else { return Err(damaged("FDSelect")) };
    let mut out = vec![0u8; n_glyphs];
    match cff.get(at) {
        Some(0) => {
            for (g, o) in out.iter_mut().enumerate() {
                *o = cff.get(at + 1 + g).copied().unwrap_or(0);
            }
        }
        Some(3) => {
            let u = |o: usize| us((at0(cff, o) << 8) | at0(cff, o + 1));
            for i in 0..u(at + 1) {
                let r = at + 3 + 3 * i;
                let v = cff.get(r + 2).copied().unwrap_or(0);
                let (a, z) = (u(r).min(n_glyphs), u(r + 3).min(n_glyphs));
                if a < z {
                    out[a..z].fill(v);
                }
            }
        }
        _ => return Err(damaged("FDSelect")),
    }
    Ok(out)
}

// ---------------------------------------------------------------- Type 2 charstrings

fn bias(n: usize) -> f64 {
    if n < 1240 {
        107.0
    } else if n < 33900 {
        1131.0
    } else {
        32768.0
    }
}

/// A cubic as line pieces no further than `tol` from the curve (Wang's bound); the start point is not repeated.
pub fn flatten_cubic(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], tol: f64, out: &mut Vec<[f64; 2]>) {
    let dev = js_max(
        (p0[0] - 2.0 * p1[0] + p2[0]).hypot(p0[1] - 2.0 * p1[1] + p2[1]),
        (p1[0] - 2.0 * p2[0] + p3[0]).hypot(p1[1] - 2.0 * p2[1] + p3[1]),
    );
    let n = js_max(1.0, js_min(64.0, ((3.0 * dev) / (4.0 * tol)).sqrt().ceil()));
    let mut k = 1.0;
    while k <= n {
        let u = k / n;
        let m = 1.0 - u;
        let (a, b, c, d) = (m * m * m, 3.0 * m * m * u, 3.0 * m * u * u, u * u * u);
        out.push([a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]]);
        k += 1.0;
    }
}

/// What a charstring runs against: the font, the local subroutines of its dictionary, the tolerance and the placing matrix.
#[derive(Clone)]
struct Env<'a> {
    font: &'a CffFont,
    locals: &'a [(usize, usize)],
    tol: f64,
    k: [f64; 6],
    off: (f64, f64),
    seac: bool,
}

impl Env<'_> {
    fn place(&self, x: f64, y: f64) -> [f64; 2] {
        let (x, y) = (x + self.off.0, y + self.off.1);
        [self.k[0] * x + self.k[2] * y + self.k[4], self.k[1] * x + self.k[3] * y + self.k[5]]
    }
}

struct Run<'a> {
    env: &'a Env<'a>,
    contours: Vec<Vec<[f64; 2]>>,
    stack: Vec<f64>,
    store: Vec<(f64, f64)>,
    x: f64,
    y: f64,
    stems: usize,
    open: Option<Vec<[f64; 2]>>,
    first: bool,
    ended: bool,
    steps: usize,
    points: usize,
}

impl<'a> Run<'a> {
    fn close(&mut self) {
        if let Some(mut open) = self.open.take() {
            if open.len() > 2 {
                let (a, z) = (open[0], open[open.len() - 1]);
                if (a[0] - z[0]).abs() < 1e-9 && (a[1] - z[1]).abs() < 1e-9 {
                    open.pop();
                }
                self.contours.push(open);
            }
        }
    }
    fn mv(&mut self, dx: f64, dy: f64) {
        self.close();
        self.x += dx;
        self.y += dy;
        self.open = Some(vec![self.env.place(self.x, self.y)]);
    }
    fn count(&mut self, n: usize) -> R<()> {
        self.points += n;
        if self.points > MAX_GLYPH_POINTS {
            return Err(damaged("glyph too complex"));
        }
        Ok(())
    }
    fn line(&mut self, dx: f64, dy: f64) -> R<()> {
        if self.open.is_none() {
            self.open = Some(vec![self.env.place(self.x, self.y)]);
        }
        self.x += dx;
        self.y += dy;
        let p = self.env.place(self.x, self.y);
        if let Some(o) = self.open.as_mut() {
            o.push(p);
        }
        self.count(1)
    }
    fn curve(&mut self, dx1: f64, dy1: f64, dx2: f64, dy2: f64, dx3: f64, dy3: f64) -> R<()> {
        if self.open.is_none() {
            self.open = Some(vec![self.env.place(self.x, self.y)]);
        }
        let (x1, y1) = (self.x + dx1, self.y + dy1);
        let (x2, y2) = (x1 + dx2, y1 + dy2);
        self.x = x2 + dx3;
        self.y = y2 + dy3;
        let (p1, p2, p3) = (self.env.place(x1, y1), self.env.place(x2, y2), self.env.place(self.x, self.y));
        let tol = self.env.tol;
        let mut added = 0;
        if let Some(o) = self.open.as_mut() {
            let p0 = o[o.len() - 1];
            let before = o.len();
            flatten_cubic(p0, p1, p2, p3, tol, o);
            added = o.len() - before;
        }
        self.count(added)
    }
    /// The first operator that clears the stack may carry the glyph's width in front; hmtx has the advance, so it is dropped.
    fn width(&mut self, extra: bool) {
        if self.first && extra && !self.stack.is_empty() {
            self.stack.remove(0);
        }
        self.first = false;
    }
    fn pop(&mut self) -> R<f64> {
        self.stack.pop().ok_or_else(|| damaged("stack"))
    }
    fn arg(&self, i: usize) -> f64 {
        self.stack.get(i).copied().unwrap_or(f64::NAN)
    }

    fn run(&mut self, s: &[u8], depth: usize) -> R<()> {
        if depth > MAX_DEPTH {
            return Err(damaged("subroutines too deep"));
        }
        let mut p = 0usize;
        while p < s.len() && !self.ended {
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return Err(damaged("glyph too long"));
            }
            let c = s[p];
            p += 1;
            if c >= 32 || c == 28 {
                if c == 28 {
                    self.stack.push(f64::from(((at0(s, p) << 24) | (at0(s, p + 1) << 16)) as i32 >> 16));
                    p += 2;
                } else if c <= 246 {
                    self.stack.push(f64::from(c) - 139.0);
                } else if c <= 250 {
                    self.stack.push(f64::from(c - 247) * 256.0 + f64::from(at0(s, p)) + 108.0);
                    p += 1;
                } else if c <= 254 {
                    self.stack.push(-f64::from(c - 251) * 256.0 - f64::from(at0(s, p)) - 108.0);
                    p += 1;
                } else {
                    let v = ((at0(s, p) << 24) | (at0(s, p + 1) << 16) | (at0(s, p + 2) << 8) | at0(s, p + 3)) as i32;
                    self.stack.push(f64::from(v) / 65536.0);
                    p += 4;
                }
                if self.stack.len() > MAX_STACK {
                    return Err(damaged("stack"));
                }
                continue;
            }
            let n = self.stack.len();
            match c {
                1 | 3 | 18 | 23 => {
                    self.width(n & 1 == 1);
                    self.stems += self.stack.len() >> 1;
                    self.stack.clear();
                }
                19 | 20 => {
                    self.width(n & 1 == 1);
                    self.stems += self.stack.len() >> 1;
                    self.stack.clear();
                    p += (self.stems + 7) >> 3;
                }
                21 => {
                    self.width(n > 2);
                    let (a, b) = (or0(self.arg(0)), or0(self.arg(1)));
                    self.mv(a, b);
                    self.stack.clear();
                }
                22 => {
                    self.width(n > 1);
                    let a = or0(self.arg(0));
                    self.mv(a, 0.0);
                    self.stack.clear();
                }
                4 => {
                    self.width(n > 1);
                    let a = or0(self.arg(0));
                    self.mv(0.0, a);
                    self.stack.clear();
                }
                5 => {
                    let mut i = 0;
                    while i + 1 < n {
                        self.line(self.arg(i), self.arg(i + 1))?;
                        i += 2;
                    }
                    self.stack.clear();
                }
                6 | 7 => {
                    for i in 0..n {
                        if (i % 2 == 0) == (c == 6) {
                            self.line(self.arg(i), 0.0)?;
                        } else {
                            self.line(0.0, self.arg(i))?;
                        }
                    }
                    self.stack.clear();
                }
                8 => {
                    let mut i = 0;
                    while i + 5 < n {
                        self.curve(self.arg(i), self.arg(i + 1), self.arg(i + 2), self.arg(i + 3), self.arg(i + 4), self.arg(i + 5))?;
                        i += 6;
                    }
                    self.stack.clear();
                }
                24 => {
                    let mut i = 0;
                    while i + 7 < n {
                        self.curve(self.arg(i), self.arg(i + 1), self.arg(i + 2), self.arg(i + 3), self.arg(i + 4), self.arg(i + 5))?;
                        i += 6;
                    }
                    if i + 1 < n {
                        self.line(self.arg(i), self.arg(i + 1))?;
                    }
                    self.stack.clear();
                }
                25 => {
                    let mut i = 0;
                    while i + 7 < n {
                        self.line(self.arg(i), self.arg(i + 1))?;
                        i += 2;
                    }
                    if i + 5 < n {
                        self.curve(self.arg(i), self.arg(i + 1), self.arg(i + 2), self.arg(i + 3), self.arg(i + 4), self.arg(i + 5))?;
                    }
                    self.stack.clear();
                }
                26 => {
                    let mut i = n & 1;
                    let mut dx1 = if i == 1 { self.arg(0) } else { 0.0 };
                    while i + 3 < n {
                        self.curve(dx1, self.arg(i), self.arg(i + 1), self.arg(i + 2), 0.0, self.arg(i + 3))?;
                        dx1 = 0.0;
                        i += 4;
                    }
                    self.stack.clear();
                }
                27 => {
                    let mut i = n & 1;
                    let mut dy1 = if i == 1 { self.arg(0) } else { 0.0 };
                    while i + 3 < n {
                        self.curve(self.arg(i), dy1, self.arg(i + 1), self.arg(i + 2), self.arg(i + 3), 0.0)?;
                        dy1 = 0.0;
                        i += 4;
                    }
                    self.stack.clear();
                }
                30 | 31 => {
                    let mut across = c == 31;
                    let mut i = 0;
                    while i + 3 < n {
                        let e = if n - i == 5 { self.arg(i + 4) } else { 0.0 };
                        if across {
                            self.curve(self.arg(i), 0.0, self.arg(i + 1), self.arg(i + 2), e, self.arg(i + 3))?;
                        } else {
                            self.curve(0.0, self.arg(i), self.arg(i + 1), self.arg(i + 2), self.arg(i + 3), e)?;
                        }
                        across = !across;
                        i += 4;
                    }
                    self.stack.clear();
                }
                10 | 29 => {
                    let env = self.env;
                    let subrs: &[(usize, usize)] = if c == 10 { env.locals } else { &env.font.globals };
                    let idx = self.pop()? + bias(subrs.len());
                    let sub = if idx >= 0.0 && idx.fract() == 0.0 { subrs.get(idx as usize) } else { None };
                    let Some(&(a, z)) = sub else { return Err(damaged("subroutine number")) };
                    self.run(&env.font.cff[a..z], depth + 1)?;
                }
                11 => return Ok(()),
                14 => {
                    self.width(n == 1 || n == 5);
                    self.close();
                    let n = self.stack.len();
                    if n >= 4 && self.env.seac {
                        let (adx, ady, bchar, achar) = (self.stack[n - 4], self.stack[n - 3], self.stack[n - 2], self.stack[n - 1]);
                        for (code2, dx, dy) in [(bchar, 0.0, 0.0), (achar, adx, ady)] {
                            if let Some((a, z, part)) = self.env.font.seac_part(code2) {
                                let penv = self.env.font.env_of(part, self.env.tol)?;
                                let sub = Env {
                                    font: self.env.font,
                                    locals: penv.locals,
                                    tol: penv.tol,
                                    k: self.env.k,
                                    off: (self.env.off.0 + dx, self.env.off.1 + dy),
                                    seac: false,
                                };
                                let part = run_charstring(&self.env.font.cff[a..z], &sub)?;
                                self.contours.extend(part);
                            }
                        }
                    }
                    self.stack.clear();
                    self.ended = true;
                }
                12 => {
                    let op = s.get(p).copied();
                    p += 1;
                    self.two_byte(op)?;
                }
                _ => self.stack.clear(),
            }
        }
        Ok(())
    }

    fn two_byte(&mut self, op: Option<u8>) -> R<()> {
        let a = |r: &Self, i: usize| r.arg(i);
        match op {
            Some(34) => {
                self.curve(a(self, 0), 0.0, a(self, 1), a(self, 2), a(self, 3), 0.0)?;
                self.curve(a(self, 4), 0.0, a(self, 5), -a(self, 2), a(self, 6), 0.0)?;
                self.stack.clear();
            }
            Some(35) => {
                self.curve(a(self, 0), a(self, 1), a(self, 2), a(self, 3), a(self, 4), a(self, 5))?;
                self.curve(a(self, 6), a(self, 7), a(self, 8), a(self, 9), a(self, 10), a(self, 11))?;
                self.stack.clear();
            }
            Some(36) => {
                self.curve(a(self, 0), a(self, 1), a(self, 2), a(self, 3), a(self, 4), 0.0)?;
                self.curve(a(self, 5), 0.0, a(self, 6), a(self, 7), a(self, 8), -(a(self, 1) + a(self, 3) + a(self, 7)))?;
                self.stack.clear();
            }
            Some(37) => {
                let dx = a(self, 0) + a(self, 2) + a(self, 4) + a(self, 6) + a(self, 8);
                let dy = a(self, 1) + a(self, 3) + a(self, 5) + a(self, 7) + a(self, 9);
                let wide = dx.abs() > dy.abs();
                self.curve(a(self, 0), a(self, 1), a(self, 2), a(self, 3), a(self, 4), a(self, 5))?;
                let (ex, ey) = if wide { (a(self, 10), -dy) } else { (-dx, a(self, 10)) };
                self.curve(a(self, 6), a(self, 7), a(self, 8), a(self, 9), ex, ey)?;
                self.stack.clear();
            }
            Some(3) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(if truthy(r) && truthy(q) { 1.0 } else { 0.0 });
            }
            Some(4) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(if truthy(r) || truthy(q) { 1.0 } else { 0.0 });
            }
            Some(5) => {
                let v = self.pop()?;
                self.stack.push(if truthy(v) { 0.0 } else { 1.0 });
            }
            Some(9) => {
                let v = self.pop()?;
                self.stack.push(v.abs());
            }
            Some(10) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(r + q);
            }
            Some(11) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(r - q);
            }
            Some(12) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(if truthy(q) { r / q } else { 0.0 });
            }
            Some(14) => {
                let v = self.pop()?;
                self.stack.push(-v);
            }
            Some(15) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(if r == q { 1.0 } else { 0.0 });
            }
            Some(18) => {
                self.pop()?;
            }
            Some(20) => {
                let (i, val) = (self.pop()?, self.pop()?);
                if i >= 0.0 && i < 32.0 {
                    match self.store.iter_mut().find(|e| e.0 == i) {
                        Some(e) => e.1 = val,
                        None => self.store.push((i, val)),
                    }
                }
            }
            Some(21) => {
                let i = self.pop()?;
                let v = self.store.iter().find(|e| e.0 == i).map_or(0.0, |e| or0(e.1));
                self.stack.push(v);
            }
            Some(22) => {
                let (v2, v1, s2, s1) = (self.pop()?, self.pop()?, self.pop()?, self.pop()?);
                self.stack.push(if v1 <= v2 { s1 } else { s2 });
            }
            Some(23) => self.stack.push(0.5),
            Some(24) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(r * q);
            }
            Some(26) => {
                let v = self.pop()?;
                self.stack.push(js_max(0.0, v).sqrt());
            }
            Some(27) => {
                let q = self.pop()?;
                self.stack.push(q);
                self.stack.push(q);
            }
            Some(28) => {
                let (q, r) = (self.pop()?, self.pop()?);
                self.stack.push(q);
                self.stack.push(r);
            }
            Some(29) => {
                let i = js_max(0.0, self.pop()?.trunc());
                if i >= self.stack.len() as f64 {
                    return Err(damaged("index"));
                }
                let v = if i.is_nan() { f64::NAN } else { self.stack[self.stack.len() - 1 - i as usize] };
                self.stack.push(v);
            }
            Some(30) => {
                let j = self.pop()?.trunc();
                let n = self.pop()?.trunc();
                if n < 0.0 || n > self.stack.len() as f64 {
                    return Err(damaged("roll"));
                }
                if truthy(n) {
                    let n = n as usize;
                    let at = self.stack.len() - n;
                    let part: Vec<f64> = self.stack.split_off(at);
                    let nf = n as f64;
                    let k = ((j % nf) + nf) % nf;
                    if k.is_nan() {
                        self.stack.extend(part);
                    } else {
                        let k = k as usize;
                        self.stack.extend_from_slice(&part[n - k..]);
                        self.stack.extend_from_slice(&part[..n - k]);
                    }
                }
            }
            _ => self.stack.clear(),
        }
        Ok(())
    }
}

/// Run one glyph's charstring.
fn run_charstring(code: &[u8], env: &Env) -> R<Vec<Vec<[f64; 2]>>> {
    let mut r = Run {
        env,
        contours: Vec::new(),
        stack: Vec::new(),
        store: Vec::new(),
        x: 0.0,
        y: 0.0,
        stems: 0,
        open: None,
        first: true,
        ended: false,
        steps: 0,
        points: 0,
    };
    r.run(code, 0)?;
    r.close();
    Ok(r.contours)
}

// ---------------------------------------------------------------- the font

#[derive(Clone, Debug, Default)]
struct FontDict {
    locals: Vec<(usize, usize)>,
    matrix: Option<Vec<f64>>,
}

/// An OpenType font with PostScript outlines, read.
#[derive(Debug)]
pub struct CffFont {
    pub units_per_em: u32,
    pub num_glyphs: usize,
    data: Vec<u8>,
    tables: HashMap<String, (usize, usize)>,
    cmap: HashMap<u32, u64>,
    n_h: usize,
    hmtx: (usize, usize),
    cff: Vec<u8>,
    globals: Vec<(usize, usize)>,
    glyphs: Vec<(usize, usize)>,
    top_matrix: Option<Vec<f64>>,
    cid: Option<(Vec<FontDict>, Vec<u8>)>,
    only: FontDict,
    charset_at: f64,
    charset: OnceLock<HashMap<i64, usize>>,
}

/// Read a font file. Errors: `kind` (not one OpenType font with Type 2 outlines), `cff2`, `damaged`.
pub fn read_cff(bytes: &[u8]) -> R<CffFont> {
    open(bytes)
}

fn open(b: &[u8]) -> R<CffFont> {
    let tables = sfnt_tables(b)?;
    if tables.contains_key("CFF2") {
        return Err(fail("cff2", ""));
    }
    for tag in ["head", "hhea", "maxp", "hmtx", "cmap", "CFF "] {
        if !tables.contains_key(tag) {
            return Err(damaged(&format!("no {tag} table")));
        }
    }
    let table = |tag: &str| -> &[u8] { tables.get(tag).map_or(&[][..], |(o, l)| &b[*o..*o + *l]) };
    let units_per_em = u16at(table("head"), 18)?;
    let n_h = us(u16at(table("hhea"), 34)?);
    let hmtx = tables["hmtx"];
    if !(16..=16384).contains(&units_per_em) || n_h == 0 {
        return Err(damaged("head"));
    }
    let cmap = read_cmap(table("cmap"))?;

    let cff = table("CFF ");
    let v0 = cff.first().copied();
    if v0 != Some(1) {
        return Err(fail(if v0 == Some(2) { "cff2" } else { "kind" }, ""));
    }
    let (_names, names_end) = read_index(cff, i64::from(byte(cff, 2)?))?;
    let (tops, tops_end) = read_index(cff, names_end)?;
    let (_strings, strings_end) = read_index(cff, tops_end)?;
    let (globals, _) = read_index(cff, strings_end)?;
    if tops.len() != 1 {
        return Err(fail("kind", ""));
    }
    let top = read_dict(&cff[tops[0].0..tops[0].1])?;
    if first(&top, 1206).unwrap_or(2.0) != 2.0 {
        return Err(fail("kind", ""));
    }
    let cs_at = first(&top, 17).ok_or_else(|| damaged("no CharStrings"))?;
    let glyphs = index_of(cff, cs_at)?;
    let n_glyphs = glyphs.len();
    let top_matrix = top.get(&1207).cloned();
    let (cid, only) = if top.contains_key(&1230) {
        let items = index_of(cff, first(&top, 1236).unwrap_or(0.0))?;
        let mut fds = Vec::new();
        for (a, z) in items {
            let f = read_dict(&cff[a..z])?;
            fds.push(FontDict { locals: local_subrs(cff, f.get(&18))?, matrix: f.get(&1207).cloned() });
        }
        let pick = read_fd_select(cff, first(&top, 1237).unwrap_or(0.0), n_glyphs)?;
        (Some((fds, pick)), FontDict::default())
    } else {
        (None, FontDict { locals: local_subrs(cff, top.get(&18))?, matrix: None })
    };
    Ok(CffFont {
        units_per_em,
        num_glyphs: n_glyphs,
        data: b.to_vec(),
        tables: tables.clone(),
        cmap,
        n_h,
        hmtx,
        cff: cff.to_vec(),
        globals,
        glyphs,
        top_matrix,
        cid,
        only,
        charset_at: first(&top, 15).unwrap_or(0.0),
        charset: OnceLock::new(),
    })
}

impl CffFont {
    /// The glyph id of a code point (0 when the font has none).
    pub fn glyph(&self, cp: u32) -> u64 {
        self.cmap.get(&cp).copied().unwrap_or(0)
    }

    /// The advance width of a glyph in font units (the last `hmtx` entry serves every glyph after it).
    pub fn advance(&self, g: usize) -> R<u32> {
        let (o, l) = self.hmtx;
        u16at(&self.data[o..o + l], 4 * g.min(self.n_h - 1))
    }

    /// The bytes of a table, if the font has it.
    pub fn table(&self, tag: &str) -> Option<&[u8]> {
        self.tables.get(tag).map(|(o, l)| &self.data[*o..*o + *l])
    }

    fn dict_of(&self, g: usize) -> R<&FontDict> {
        match &self.cid {
            Some((fds, pick)) => pick.get(g).and_then(|p| fds.get(usize::from(*p))).ok_or_else(|| damaged("FDArray")),
            None => Ok(&self.only),
        }
    }

    fn env_of(&self, g: usize, tol: f64) -> R<Env<'_>> {
        let d = self.dict_of(g)?;
        let m = if self.top_matrix.is_some() || d.matrix.is_some() {
            times(d.matrix.as_deref().unwrap_or(&IDENTITY), self.top_matrix.as_deref().unwrap_or(&IDENTITY))
        } else {
            [0.001, 0.0, 0.0, 0.001, 0.0, 0.0]
        };
        let u = f64::from(self.units_per_em);
        Ok(Env { font: self, locals: &d.locals, tol, k: m.map(|v| v * u), off: (0.0, 0.0), seac: false })
    }

    /// The charstring range and glyph id of the glyph a standard-encoding code names (accented `endchar`), if any.
    fn seac_part(&self, code: f64) -> Option<(usize, usize, usize)> {
        let charset = self.charset.get_or_init(|| read_charset(&self.cff, self.charset_at, self.num_glyphs));
        match charset.get(&standard_sid(code)) {
            Some(&part) if part != 0 => self.glyphs.get(part).map(|&(a, z)| (a, z, part)),
            _ => None,
        }
    }

    /// Closed polylines of a glyph in font units, y up, wound the TrueType way, curves flattened to `tol`.
    pub fn contours(&self, g: i64, tol: f64) -> R<Vec<Vec<[f64; 2]>>> {
        if g < 0 || g as usize >= self.num_glyphs {
            return Ok(Vec::new());
        }
        let g = g as usize;
        let mut env = self.env_of(g, tol)?;
        env.seac = self.cid.is_none();
        let (a, z) = self.glyphs[g];
        let out = run_charstring(&self.cff[a..z], &env)?;
        Ok(out
            .into_iter()
            .map(|mut l| {
                l.reverse();
                l
            })
            .filter(|l| l.len() >= 3)
            .collect())
    }
}
