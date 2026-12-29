//! dwg/proxy-graphics.js (0.17.0) — the picture an object of another program is saved with (the picture's bytes are never changed).
//!
//! [`read_proxy_graphics`] reads the records: a 4-byte length (counting its own 8-byte head), a 4-byte type, then the body, padded to four
//! bytes. A record of a type not known is skipped by its length; an optional head in front holds the total length and the record count.
//! Numbers are little-endian int32 and double. Items are plain shapes (points `[x, y, z]`), each with what the trait records set before
//! it, its clip polygon and the pushed transform already applied. Counts in the stream are untrusted: each is checked against the bytes
//! left before anything is allocated. A record that is short or wrong is skipped (counted under its type).
//!
//! Text is read one code unit at a time, as the JS does; a lone surrogate (2-byte text) becomes U+FFFD here.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::collections::BTreeMap;

/// Record type numbers of the published description of the picture.
pub mod rec {
    pub const EXTENTS: u32 = 1;
    pub const CIRCLE: u32 = 2;
    pub const CIRCLE3: u32 = 3;
    pub const ARC3: u32 = 4;
    pub const ARC: u32 = 5;
    pub const POLYLINE: u32 = 6;
    pub const POLYGON: u32 = 7;
    pub const MESH: u32 = 8;
    pub const SHELL: u32 = 9;
    pub const TEXT: u32 = 10;
    pub const TEXT2: u32 = 11;
    pub const XLINE: u32 = 12;
    pub const RAY: u32 = 13;
    pub const COLOR: u32 = 14;
    pub const LAYER: u32 = 15;
    pub const LINETYPE: u32 = 16;
    pub const MARKER: u32 = 17;
    pub const FILL: u32 = 18;
    pub const TRUECOLOR: u32 = 20;
    pub const LINEWEIGHT: u32 = 21;
    pub const LTSCALE: u32 = 22;
    pub const THICKNESS: u32 = 23;
    pub const PUSH_CLIP: u32 = 25;
    pub const POP_CLIP: u32 = 26;
    pub const PUSH_XFORM: u32 = 27;
    pub const POP_XFORM: u32 = 29;
}

pub const MAX_ITEMS: usize = 200_000;

pub type P3 = [f64; 3];
/// Row-major 4x4.
pub type M4 = [f64; 16];

/// What an item is.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Circle { center: P3, r: f64 },
    Arc { center: P3, r: f64, a0: f64, a1: f64 },
    Line { a: P3, b: P3 },
    Polyline { pts: Vec<P3> },
    Polygon { pts: Vec<P3>, filled: bool },
    Text { pos: P3, height: f64, rotation: f64, width_factor: f64, oblique: f64, text: String },
    Xline { a: P3, b: P3 },
    Ray { a: P3, b: P3 },
}

/// One item with its traits.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub shape: Shape,
    pub color: i32,
    pub layer: Option<i32>,
    pub linetype: Option<i32>,
    pub lineweight: Option<i32>,
    pub true_color: Option<u32>,
    /// a polygon `[x, y]` or none
    pub clip: Option<Vec<[f64; 2]>>,
}

/// `{ items, skipped: { <type>: n }, truncated }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proxy {
    pub items: Vec<Item>,
    pub skipped: BTreeMap<u32, usize>,
    pub truncated: bool,
}

/// The 310 chunks of a DXF object (hex text) as one byte array (`groups` = `(code, value)`; reading stops at group 93 once a chunk is held).
pub fn proxy_bytes_from_dxf(groups: &[(i64, String)]) -> Vec<u8> {
    let mut hex = String::new();
    let mut any = false;
    for (c, v) in groups {
        if *c == 93 && any {
            break;
        }
        if *c == 310 {
            any = true;
            hex.extend(v.chars().filter(char::is_ascii_hexdigit));
        }
    }
    let b = hex.as_bytes();
    (0..b.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect()
}

struct Body<'a> {
    d: &'a [u8],
    o: usize,
    end: usize,
}
type R<T> = Result<T, ()>;
impl Body<'_> {
    fn left(&self) -> usize {
        self.end - self.o
    }
    fn need(&self, n: usize) -> R<()> {
        if self.o + n > self.end { Err(()) } else { Ok(()) }
    }
    fn i(&mut self) -> R<i32> {
        self.need(4)?;
        let v = i32::from_le_bytes([self.d[self.o], self.d[self.o + 1], self.d[self.o + 2], self.d[self.o + 3]]);
        self.o += 4;
        Ok(v)
    }
    fn d(&mut self) -> R<f64> {
        self.need(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(&self.d[self.o..self.o + 8]);
        self.o += 8;
        Ok(f64::from_le_bytes(a))
    }
    fn p(&mut self) -> R<P3> {
        Ok([self.d()?, self.d()?, self.d()?])
    }
    /// A count of items of `size` bytes each: it must fit in what is left.
    fn count(&mut self, size: usize) -> R<usize> {
        let n = self.i()?;
        if n < 0 || (n as usize) * size > self.left() {
            return Err(());
        }
        Ok(n as usize)
    }
    fn pts(&mut self, n: usize) -> R<Vec<P3>> {
        (0..n).map(|_| self.p()).collect()
    }
    fn skip(&mut self, n: usize) -> R<()> {
        self.need(n)?;
        self.o += n;
        Ok(())
    }
}

const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
fn pad4(n: usize) -> usize {
    (n + 3) & !3
}
/// `m` (row-major 4x4) after `n`, so `n` applies first.
fn mul(m: &M4, n: &M4) -> M4 {
    let mut r = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            r[i * 4 + j] = m[i * 4] * n[j] + m[i * 4 + 1] * n[4 + j] + m[i * 4 + 2] * n[8 + j] + m[i * 4 + 3] * n[12 + j];
        }
    }
    r
}
fn xp(m: &M4, p: P3) -> P3 {
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}

/// `circum(a, b, c)`: the circle through three points (the points' plane) -> `(centre, r)`.
pub fn circum(a: P3, b: P3, c: P3) -> Option<(P3, f64)> {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let w = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let w2 = w[0].powi(2) + w[1].powi(2) + w[2].powi(2);
    if !(w2 > 1e-24) {
        return None;
    }
    let uu = u[0].powi(2) + u[1].powi(2) + u[2].powi(2);
    let vv = v[0].powi(2) + v[1].powi(2) + v[2].powi(2);
    let cross = |p: P3, q: P3| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
    let (vw, wu) = (cross(v, w), cross(w, u));
    let c0 = [0, 1, 2].map(|k| a[k] + (uu * vw[k] + vv * wu[k]) / (2.0 * w2));
    let r = ((c0[0] - a[0]).powi(2) + (c0[1] - a[1]).powi(2) + (c0[2] - a[2]).powi(2)).sqrt();
    if r.is_finite() && r > 0.0 { Some((c0, r)) } else { None }
}
const TAU: f64 = std::f64::consts::PI * 2.0;
fn up_to(a0: f64, mut a1: f64) -> f64 {
    // an infinite end would not stop in the JS either; here it is left as it is
    let mut guard = 0;
    while a1 <= a0 && guard < 100_000 {
        a1 += TAU;
        guard += 1;
    }
    a1
}

/// `readProxyGraphics(bytes)`.
pub fn read_proxy_graphics(bytes: &[u8]) -> Proxy {
    let mut res = Proxy::default();
    let n = bytes.len();
    if n < 8 {
        res.truncated = n != 0;
        return res;
    }
    let u32at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let mut o = 0usize;
    // an optional head: total length, record count; the first record follows
    if n >= 16 && u32at(0) as usize == n {
        let first = u32at(8) as usize;
        if first >= 8 && first <= n - 8 {
            o = 8;
        }
    }
    let (mut color, mut layer, mut linetype, mut lineweight, mut true_color): (i32, Option<i32>, Option<i32>, Option<i32>, Option<u32>) =
        (256, None, None, None, None);
    let mut fill = false;
    let mut matrix = IDENT;
    let mut xf_stack: Vec<M4> = Vec::new();
    let mut clip_stack: Vec<Vec<[f64; 2]>> = Vec::new();
    while o + 8 <= n {
        let (len, ty) = (u32at(o) as usize, u32at(o + 4));
        if len < 8 || o + len > n {
            res.truncated = true;
            break;
        }
        let mut b = Body { d: bytes, o: o + 8, end: o + len };
        o += len;
        let scale = |m: &M4| {
            let h = cc_cad::js::hypot(m[0], m[4]);
            if h == 0.0 || h.is_nan() { 1.0 } else { h }
        };
        let mut out: Vec<Shape> = Vec::new();
        let r: R<()> = (|| {
            match ty {
                rec::COLOR => {
                    color = b.i()?;
                    true_color = None;
                }
                rec::TRUECOLOR => true_color = Some(b.i()? as u32),
                rec::LAYER => layer = Some(b.i()?),
                rec::LINETYPE => linetype = Some(b.i()?),
                rec::LINEWEIGHT => lineweight = Some(b.i()?),
                rec::FILL => fill = b.i()? != 0,
                rec::EXTENTS | rec::MARKER | rec::LTSCALE | rec::THICKNESS => {}
                rec::PUSH_XFORM => {
                    let mut m = [0.0; 16];
                    for x in &mut m {
                        *x = b.d()?;
                    }
                    xf_stack.push(matrix);
                    matrix = mul(&matrix, &m);
                }
                rec::POP_XFORM => {
                    if let Some(m) = xf_stack.pop() {
                        matrix = m;
                    }
                }
                rec::PUSH_CLIP => {
                    let k = b.count(24)?;
                    let pts = b.pts(k)?;
                    clip_stack.push(
                        pts.iter()
                            .map(|p| {
                                let q = xp(&matrix, *p);
                                [q[0], q[1]]
                            })
                            .collect(),
                    );
                }
                rec::POP_CLIP => {
                    clip_stack.pop();
                }
                rec::CIRCLE => {
                    let (c, r) = (b.p()?, b.d()?);
                    out.push(Shape::Circle { center: xp(&matrix, c), r: r * scale(&matrix) });
                }
                rec::CIRCLE3 => {
                    let p = b.pts(3)?;
                    let (c, r) = circum(p[0], p[1], p[2]).ok_or(())?;
                    out.push(Shape::Circle { center: xp(&matrix, c), r: r * scale(&matrix) });
                }
                rec::ARC => {
                    let (c, r, nrm, st, sweep) = (b.p()?, b.d()?, b.p()?, b.p()?, b.d()?);
                    let th = st[1].atan2(st[0]);
                    if nrm[2] < 0.0 {
                        arc_out(&mut out, &matrix, c, r, th - sweep, th)
                    } else {
                        arc_out(&mut out, &matrix, c, r, th, th + sweep)
                    }
                }
                rec::ARC3 => {
                    let p = b.pts(3)?;
                    let (c, r) = circum(p[0], p[1], p[2]).ok_or(())?;
                    let ang = |q: P3| (q[1] - c[1]).atan2(q[0] - c[0]);
                    let turn = (p[1][0] - p[0][0]) * (p[2][1] - p[1][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[1][0]);
                    if turn >= 0.0 {
                        let a0 = ang(p[0]);
                        arc_out(&mut out, &matrix, c, r, a0, up_to(a0, ang(p[2])));
                    } else {
                        let a0 = ang(p[2]);
                        arc_out(&mut out, &matrix, c, r, a0, up_to(a0, ang(p[0])));
                    }
                }
                rec::POLYLINE | rec::POLYGON => {
                    let k = b.count(24)?;
                    let pts: Vec<P3> = b.pts(k)?.into_iter().map(|p| xp(&matrix, p)).collect();
                    out.push(if ty == rec::POLYGON { Shape::Polygon { pts, filled: fill } } else { Shape::Polyline { pts } });
                }
                rec::XLINE | rec::RAY => {
                    let (a, c) = (b.p()?, b.p()?);
                    let (a, c) = (xp(&matrix, a), xp(&matrix, c));
                    out.push(if ty == rec::XLINE { Shape::Xline { a, b: c } } else { Shape::Ray { a, b: c } });
                }
                rec::TEXT | rec::TEXT2 => {
                    let pos = b.p()?;
                    b.p()?;
                    let dir = b.p()?;
                    let len2 = b.i()?;
                    let wide = ty == rec::TEXT2;
                    let size = if wide { 2usize } else { 1 };
                    if len2 < 0 || (len2 as usize + 1) * size > b.left() {
                        return Err(());
                    }
                    let len2 = len2 as usize;
                    let at = b.o;
                    b.skip(pad4((len2 + 1) * size))?;
                    let text: String = if wide {
                        let units: Vec<u16> = (0..len2).map(|k| u16::from_le_bytes([bytes[at + k * 2], bytes[at + k * 2 + 1]])).collect();
                        String::from_utf16_lossy(&units)
                    } else {
                        (0..len2).map(|k| char::from(bytes[at + k])).collect()
                    };
                    let (height, width_factor, oblique) = (b.d()?, b.d()?, b.d()?);
                    let rot = matrix[4].atan2(matrix[0]);
                    out.push(Shape::Text {
                        pos: xp(&matrix, pos),
                        height: height * scale(&matrix),
                        rotation: dir[1].atan2(dir[0]) + rot,
                        width_factor,
                        oblique,
                        text,
                    });
                }
                rec::MESH => {
                    let (rows, cols) = (b.i()?, b.i()?);
                    if rows < 0 || cols < 0 || (rows as f64) * (cols as f64) * 24.0 > b.left() as f64 {
                        return Err(());
                    }
                    let (rows, cols) = (rows as usize, cols as usize);
                    let g: Vec<P3> = b.pts(rows * cols)?.into_iter().map(|p| xp(&matrix, p)).collect();
                    for r in 0..rows {
                        for c in 0..cols {
                            if c + 1 < cols {
                                out.push(Shape::Line { a: g[r * cols + c], b: g[r * cols + c + 1] });
                            }
                            if r + 1 < rows {
                                out.push(Shape::Line { a: g[r * cols + c], b: g[(r + 1) * cols + c] });
                            }
                        }
                    }
                }
                rec::SHELL => {
                    let k = b.count(24)?;
                    let v: Vec<P3> = b.pts(k)?.into_iter().map(|p| xp(&matrix, p)).collect();
                    let m = b.count(4)?;
                    let mut seen = std::collections::HashSet::new();
                    let list: Vec<i32> = (0..m).map(|_| b.i()).collect::<R<_>>()?;
                    let mut j = 0usize;
                    while j < list.len() {
                        let cnt = list[j].unsigned_abs() as usize;
                        j += 1;
                        if cnt > list.len() - j {
                            return Err(());
                        }
                        let f = &list[j..j + cnt];
                        j += cnt;
                        if f.iter().any(|&x| x < 0 || x as usize >= k) {
                            continue;
                        }
                        for q in 0..cnt {
                            let (a, c) = (f[q] as usize, f[(q + 1) % cnt] as usize);
                            if a == c {
                                continue;
                            }
                            let key = if a < c { (a, c) } else { (c, a) };
                            if seen.insert(key) {
                                out.push(Shape::Line { a: v[a], b: v[c] });
                            }
                        }
                    }
                }
                _ => {
                    *res.skipped.entry(ty).or_insert(0) += 1;
                }
            }
            Ok(())
        })();
        match r {
            Ok(()) => {
                for shape in out {
                    if res.items.len() < MAX_ITEMS {
                        res.items.push(Item { shape, color, layer, linetype, lineweight, true_color, clip: clip_stack.last().cloned() });
                    }
                }
            }
            // the items of a record that went wrong are not kept (the JS pushes as it goes: a record's first items stay)
            Err(()) => {
                *res.skipped.entry(ty).or_insert(0) += 1;
                for shape in out {
                    if res.items.len() < MAX_ITEMS {
                        res.items.push(Item { shape, color, layer, linetype, lineweight, true_color, clip: clip_stack.last().cloned() });
                    }
                }
            }
        }
    }
    if o < n && !res.truncated {
        res.truncated = true;
    }
    res
}

fn arc_out(out: &mut Vec<Shape>, m: &M4, c: P3, r: f64, mut a0: f64, mut a1: f64) {
    let h = cc_cad::js::hypot(m[0], m[4]);
    let s = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    let rot = m[4].atan2(m[0]);
    let mirrored = m[0] * m[5] - m[1] * m[4] < 0.0;
    if mirrored {
        let (b0, b1) = (rot - a1, rot - a0);
        a0 = b0;
        a1 = b1;
    } else {
        a0 += rot;
        a1 += rot;
    }
    out.push(Shape::Arc { center: xp(m, c), r: r * s, a0, a1: up_to(a0, a1) });
}
