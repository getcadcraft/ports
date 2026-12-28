//! shx.js (0.17.0): compiled shape fonts (.shx) read as strokes (0.8 D8.7). Built from the published description of the shape-file
//! format: [`parse_shx`], [`glyph_strokes`], [`char_glyph`], [`text_strokes`], [`text_advance`], [`char_advance`], [`default_code`].
//!
//! Shape byte codes: 0 end, 1 pen down, 2 pen up, 3 / 4 divide / multiply the scale by the next byte, 5 / 6 push / pop the position,
//! 7 draw another shape (one byte; two in a unifont, the high byte first), 8 one displacement (dx, dy), 9 displacements until (0, 0),
//! 0A octant arc, 0B fractional arc, 0C bulge arc, 0D bulge arcs until (0, 0), 0E the next code, with its operands, is for vertical
//! text only, 10-FF a vector: length in the high nibble, one of 16 directions in the low.
//! The per-font glyph caches are `RefCell`s on the font.

use crate::ix::{at, put, sl};
use crate::jsmath::JsMath;
use cc_cad::js;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// `ShxError`: a file that is not a shape font, is cut off, or lies about its sizes; a shape that runs too long.
#[derive(Clone, Debug, PartialEq)]
pub struct ShxError(pub String);
impl core::fmt::Display for ShxError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}
fn err<T>(m: &str) -> Result<T, ShxError> {
    Err(ShxError(m.to_string()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShxKind {
    Shapes,
    Unifont,
    Bigfont,
}

/// A glyph's strokes `[x, y, x, y, ...]` in the font's own units from (0, 0), and where the pen ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub strokes: Vec<Vec<f64>>,
    pub end_x: f64,
    pub end_y: f64,
    /// why the shape could not be drawn (its strokes are then none)
    pub bad: Option<String>,
}
/// `charGlyph`'s answer: the glyph a character is drawn with and its scale for capitals 1 high.
#[derive(Clone, Debug, PartialEq)]
pub struct CharGlyph {
    pub g: Rc<Glyph>,
    pub k: f64,
    pub missing: bool,
}

pub struct ShxFont {
    pub kind: ShxKind,
    pub name: String,
    pub above: u8,
    pub below: u8,
    pub modes: u8,
    /// an extended big font's width
    pub width: Option<u8>,
    pub ranges: Vec<(u16, u16)>,
    pub shapes: HashMap<u32, Vec<u8>>,
    cache: RefCell<HashMap<u32, Option<Rc<Glyph>>>>,
    chars: RefCell<HashMap<char, Option<CharGlyph>>>,
}
impl core::fmt::Debug for ShxFont {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "ShxFont({:?} {:?} above={} shapes={})", self.kind, self.name, self.above, self.shapes.len())
    }
}

const MAX_SHAPES: usize = 70000;
const MAX_OPS: usize = 200_000;
const MAX_DEPTH: usize = 8;

fn u16_at(b: &[u8], p: usize) -> usize {
    usize::from(b.get(p).copied().unwrap_or(0)) | (usize::from(b.get(p + 1).copied().unwrap_or(0)) << 8)
}
fn u32_at(b: &[u8], p: usize) -> usize {
    u16_at(b, p) | (u16_at(b, p + 2) << 16)
}

fn cstr(b: &[u8]) -> Result<(String, usize), ShxError> {
    let q = b.iter().position(|c| *c == 0).ok_or_else(|| ShxError("a shape name has no end".into()))?;
    Ok((sl(b, 0, q).iter().map(|c| char::from(*c)).collect(), q + 1))
}

/// `parseShx(bytes)`
pub fn parse_shx(b: &[u8]) -> Result<ShxFont, ShxError> {
    let head: String = b.iter().take(40).map(|c| char::from(*c)).collect();
    let kind = ["shapes", "unifont", "bigfont"]
        .iter()
        .find_map(|k| {
            let pre = format!("AutoCAD-86 {k} 1.");
            let rest = head.strip_prefix(&pre)?;
            let mut cs = rest.chars();
            let v = cs.next()?;
            (v == '0' || v == '1').then_some(())?;
            cs.as_str().starts_with("\r\n\u{1a}").then(|| (*k, pre.len() + 1 + 3))
        })
        .ok_or_else(|| ShxError("not a compiled shape font".into()))?;
    let (kname, mut p) = kind;
    let kind = match kname {
        "shapes" => ShxKind::Shapes,
        "unifont" => ShxKind::Unifont,
        _ => ShxKind::Bigfont,
    };
    let need = |p: usize, n: usize| -> Result<(), ShxError> { if p + n > b.len() { err("the file is cut off") } else { Ok(()) } };
    let mut font = ShxFont {
        kind,
        name: String::new(),
        above: 0,
        below: 0,
        modes: 0,
        width: None,
        ranges: Vec::new(),
        shapes: HashMap::new(),
        cache: RefCell::new(HashMap::new()),
        chars: RefCell::new(HashMap::new()),
    };
    let header = |font: &mut ShxFont, data: &[u8]| -> Result<(), ShxError> {
        let (s, next) = cstr(data)?;
        font.name = s;
        font.above = data.get(next).copied().unwrap_or(0);
        font.below = data.get(next + 1).copied().unwrap_or(0);
        font.modes = data.get(next + 2).copied().unwrap_or(0);
        if kind == ShxKind::Bigfont && data.len() >= next + 5 {
            font.below = 0;
            font.width = Some(data.get(next + 3).copied().unwrap_or(0));
        }
        Ok(())
    };
    match kind {
        ShxKind::Shapes => {
            need(p, 6)?;
            let count = u16_at(b, p + 4);
            p += 6;
            if count > MAX_SHAPES {
                return err("too many shapes");
            }
            need(p, count * 4)?;
            let mut index = Vec::new();
            for _ in 0..count {
                index.push((u16_at(b, p), u16_at(b, p + 2)));
                p += 4;
            }
            for (code, len) in index {
                need(p, len)?;
                let data = sl(b, p, p + len);
                p += len;
                if code == 0 {
                    header(&mut font, data)?;
                } else {
                    font.shapes.insert(code as u32, data.to_vec());
                }
            }
        }
        ShxKind::Unifont => {
            need(p, 6)?;
            let count = u32_at(b, p);
            let hl = u16_at(b, p + 4);
            p += 6;
            if count > MAX_SHAPES {
                return err("too many shapes");
            }
            need(p, hl)?;
            header(&mut font, sl(b, p, p + hl))?;
            p += hl;
            let mut i = 0;
            while i < count && p + 4 <= b.len() {
                let code = u16_at(b, p);
                let len = u16_at(b, p + 2);
                p += 4;
                need(p, len)?;
                font.shapes.insert(code as u32, sl(b, p, p + len).to_vec());
                p += len;
                i += 1;
            }
        }
        ShxKind::Bigfont => {
            need(p, 6)?;
            let count = u16_at(b, p + 2);
            let ranges = u16_at(b, p + 4);
            p += 6;
            if count > MAX_SHAPES {
                return err("too many shapes");
            }
            need(p, ranges * 4 + count * 8)?;
            for _ in 0..ranges {
                font.ranges.push((u16_at(b, p) as u16, u16_at(b, p + 2) as u16));
                p += 4;
            }
            let mut index = Vec::new();
            for _ in 0..count {
                index.push((u16_at(b, p), u16_at(b, p + 2), u32_at(b, p + 4)));
                p += 8;
            }
            for (code, len, off) in index {
                if len == 0 && off == 0 {
                    continue;
                }
                if off + len > b.len() {
                    return err("a shape lies past the end of the file");
                }
                let data = sl(b, off, off + len);
                if code == 0 {
                    header(&mut font, data)?;
                } else {
                    font.shapes.insert(code as u32, data.to_vec());
                }
            }
        }
    }
    if font.shapes.is_empty() {
        return err("the font has no shapes");
    }
    Ok(font)
}

const DIRS: [[f64; 2]; 16] = [
    [1.0, 0.0],
    [1.0, 0.5],
    [1.0, 1.0],
    [0.5, 1.0],
    [0.0, 1.0],
    [-0.5, 1.0],
    [-1.0, 1.0],
    [-1.0, 0.5],
    [-1.0, 0.0],
    [-1.0, -0.5],
    [-1.0, -1.0],
    [-0.5, -1.0],
    [0.0, -1.0],
    [0.5, -1.0],
    [1.0, -1.0],
    [1.0, -0.5],
];
const ARC_STEP: f64 = core::f64::consts::PI / 12.0;

/// `sb(v)`: a byte as a signed one (a missing byte is NaN, as an undefined one is in the JS).
fn sb(v: Option<u8>) -> f64 {
    match v {
        Some(v) if v > 127 => f64::from(v) - 256.0,
        Some(v) => f64::from(v),
        None => f64::NAN,
    }
}

struct St {
    x: f64,
    y: f64,
    mul: f64,
    div: f64,
    down: bool,
    /// the last stroke is the open one
    cur: bool,
    strokes: Vec<Vec<f64>>,
    stack: Vec<[f64; 2]>,
    ops: usize,
}
impl St {
    fn new(ops: usize) -> St {
        St { x: 0.0, y: 0.0, mul: 1.0, div: 1.0, down: true, cur: false, strokes: Vec::new(), stack: Vec::new(), ops }
    }
    fn open(&mut self) {
        if !self.cur {
            self.strokes.push(vec![self.x, self.y]);
            self.cur = true;
        }
    }
    fn push_pt(&mut self, x: f64, y: f64) {
        if let Some(s) = self.strokes.last_mut() {
            s.push(x);
            s.push(y);
        }
    }
    fn put(&mut self, x: f64, y: f64) {
        if !self.down {
            return;
        }
        self.open();
        self.push_pt(x, y);
    }
    fn mv(&mut self, dx: f64, dy: f64) {
        let nx = self.x + dx * self.mul / self.div;
        let ny = self.y + dy * self.mul / self.div;
        if self.down {
            self.open();
            self.push_pt(nx, ny);
        } else {
            self.cur = false;
        }
        self.x = nx;
        self.y = ny;
    }
    fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) {
        let n = js::max(2.0, ((a1 - a0).abs() / ARC_STEP).ceil());
        let mut k = 1.0;
        while k <= n {
            let a = a0 + (a1 - a0) * k / n;
            let x = cx + r * a.jcos();
            let y = cy + r * a.jsin();
            if self.down {
                self.put(x, y);
            }
            self.x = x;
            self.y = y;
            k += 1.0;
        }
        if !self.down {
            self.cur = false;
        }
    }
    fn bulge(&mut self, dx: f64, dy: f64, bl: f64) {
        let (x0, y0) = (self.x, self.y);
        let x1 = x0 + dx * self.mul / self.div;
        let y1 = y0 + dy * self.mul / self.div;
        if bl == 0.0 || bl.is_nan() {
            self.mv(dx, dy);
            return;
        }
        let chord = js::hypot(x1 - x0, y1 - y0);
        if chord == 0.0 {
            return;
        }
        let th = 4.0 * bl.jatan();
        let r = chord / (2.0 * (th.abs() / 2.0).jsin());
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let hh = r * (th / 2.0).jcos() * js::sign(bl);
        let cx = mx - (y1 - y0) / chord * hh;
        let cy = my + (x1 - x0) / chord * hh;
        let a0 = (y0 - cy).jatan2(x0 - cx);
        self.arc(cx, cy, r, a0, a0 + th);
        self.x = x1;
        self.y = y1;
    }
    fn tick(&mut self) -> Result<(), ShxError> {
        self.ops += 1;
        if self.ops > MAX_OPS { err("a shape runs too long") } else { Ok(()) }
    }
}

/// How many bytes follow the code at i (its operands): the code after 0E is left out whole.
fn operands(font: &ShxFont, bytes: &[u8], i: usize) -> usize {
    let Some(&c) = bytes.get(i) else { return 0 };
    if c >= 0x10 {
        return 0;
    }
    let pairs = |step: usize| -> usize {
        let mut n = 0;
        while i + 2 + n < bytes.len()
            && (bytes.get(i + 1 + n).copied().unwrap_or(0) != 0 || bytes.get(i + 2 + n).copied().unwrap_or(0) != 0)
        {
            n += step;
        }
        n + 2
    };
    match c {
        3 | 4 => 1,
        7 => {
            if font.kind == ShxKind::Unifont {
                2
            } else if font.kind == ShxKind::Bigfont && bytes.get(i + 1) == Some(&0) {
                7
            } else {
                1
            }
        }
        8 | 0x0a => 2,
        0x0b => 5,
        0x0c => 3,
        9 => pairs(2),
        0x0d => pairs(3),
        _ => 0,
    }
}

fn run(font: &ShxFont, bytes: &[u8], st: &mut St, depth: usize) -> Result<(), ShxError> {
    let wide = font.kind == ShxKind::Unifont;
    let big = font.kind == ShxKind::Bigfont;
    let g = |i: usize| bytes.get(i).copied();
    let mut i = 0;
    while i < bytes.len() && at(bytes, i) != 0 {
        i += 1;
    }
    i += 1;
    while i < bytes.len() {
        st.tick()?;
        let c = at(bytes, i);
        i += 1;
        if c == 0 {
            return Ok(());
        }
        if c >= 0x10 {
            let len = f64::from(c >> 4);
            let d = at(&DIRS, usize::from(c & 15));
            st.mv(d[0] * len, d[1] * len);
            continue;
        }
        match c {
            1 => st.down = true,
            2 => {
                st.down = false;
                st.cur = false;
            }
            3 => {
                let v = g(i);
                i += 1;
                match v {
                    Some(v) if v != 0 => st.div *= f64::from(v),
                    _ => return err("a shape divides the scale by 0"),
                }
            }
            4 => {
                st.mul *= g(i).map_or(1.0, f64::from);
                i += 1;
            }
            5 => {
                if st.stack.len() > 4 {
                    return err("the position stack overflows");
                }
                st.stack.push([st.x, st.y]);
            }
            6 => {
                if let Some(q) = st.stack.pop() {
                    st.x = q[0];
                    st.y = q[1];
                    st.cur = false;
                }
            }
            7 => {
                if big && g(i) == Some(0) {
                    let code = (usize::from(g(i + 1).unwrap_or(0)) << 8) | usize::from(g(i + 2).unwrap_or(0));
                    let (ox, oy, w, h) = (
                        f64::from(g(i + 3).unwrap_or(0)),
                        f64::from(g(i + 4).unwrap_or(0)),
                        f64::from(g(i + 5).unwrap_or(0)),
                        f64::from(g(i + 6).unwrap_or(0)),
                    );
                    i += 7;
                    if let Some(sub) = font.shapes.get(&(code as u32)).filter(|_| depth < MAX_DEPTH) {
                        let mut s2 = St::new(st.ops);
                        run(font, sub, &mut s2, depth + 1)?;
                        st.ops = s2.ops;
                        let fw = font.width.map_or(0.0, f64::from);
                        let fa = f64::from(font.above);
                        let kx = st.mul / st.div * if fw > 0.0 { w / fw } else { 1.0 };
                        let ky = st.mul / st.div * if fa > 0.0 { h / fa } else { 1.0 };
                        let bx = st.x + ox * st.mul / st.div;
                        let by = st.y + oy * st.mul / st.div;
                        for s in &s2.strokes {
                            let mut o = vec![0.0; s.len()];
                            let mut k = 0;
                            while k + 1 < s.len() {
                                let w_ = bx + at(s, k) * kx;
                                put(&mut o, k, w_);
                                let w_ = by + at(s, k + 1) * ky;
                                put(&mut o, k + 1, w_);
                                k += 2;
                            }
                            st.strokes.push(o);
                        }
                        st.cur = false;
                    }
                    continue;
                }
                let code = if wide {
                    (usize::from(g(i).unwrap_or(0)) << 8) | usize::from(g(i + 1).unwrap_or(0))
                } else {
                    g(i).map_or(usize::MAX, usize::from)
                };
                i += if wide { 2 } else { 1 };
                if let Some(sub) = font.shapes.get(&(code as u32)).filter(|_| depth < MAX_DEPTH && code != usize::MAX) {
                    let keep = (st.mul, st.div);
                    run(font, sub, st, depth + 1)?;
                    st.mul = keep.0;
                    st.div = keep.1;
                }
            }
            8 => {
                st.mv(sb(g(i)), sb(g(i + 1)));
                i += 2;
            }
            9 => loop {
                if i + 1 >= bytes.len() {
                    break;
                }
                let (dx, dy) = (sb(g(i)), sb(g(i + 1)));
                i += 2;
                if dx == 0.0 && dy == 0.0 {
                    break;
                }
                st.mv(dx, dy);
                st.tick()?;
            },
            0x0a => {
                let r = f64::from(g(i).unwrap_or(0)) * st.mul / st.div;
                let o = g(i + 1).unwrap_or(0);
                i += 2;
                let cw = o & 0x80 != 0;
                let s0 = f64::from((o >> 4) & 7);
                let span = if o & 7 != 0 { f64::from(o & 7) } else { 8.0 };
                let a0 = s0 * core::f64::consts::PI / 4.0;
                let a1 = a0 + (if cw { -1.0 } else { 1.0 }) * span * core::f64::consts::PI / 4.0;
                st.arc(st.x - r * a0.jcos(), st.y - r * a0.jsin(), r, a0, a1);
            }
            0x0b => {
                let so = f64::from(g(i).unwrap_or(0));
                let eo = f64::from(g(i + 1).unwrap_or(0));
                let r = ((usize::from(g(i + 2).unwrap_or(0)) << 8) | usize::from(g(i + 3).unwrap_or(0))) as f64 * st.mul / st.div;
                let o = g(i + 4).unwrap_or(0);
                i += 5;
                let cw = o & 0x80 != 0;
                let s0 = f64::from((o >> 4) & 7);
                let span = (if o & 7 != 0 { f64::from(o & 7) } else { 8.0 }) - if eo != 0.0 { 1.0 } else { 0.0 };
                let sg = if cw { -1.0 } else { 1.0 };
                let a0 = (s0 + sg * so / 256.0) * core::f64::consts::PI / 4.0;
                let a1 = (s0 + sg * (span + eo / 256.0)) * core::f64::consts::PI / 4.0;
                st.arc(st.x - r * a0.jcos(), st.y - r * a0.jsin(), r, a0, a1);
            }
            0x0c => {
                st.bulge(sb(g(i)), sb(g(i + 1)), sb(g(i + 2)) / 127.0);
                i += 3;
            }
            0x0d => loop {
                if i + 1 >= bytes.len() {
                    break;
                }
                let (dx, dy) = (sb(g(i)), sb(g(i + 1)));
                i += 2;
                if dx == 0.0 && dy == 0.0 {
                    break;
                }
                let bl = sb(Some(g(i).unwrap_or(0))) / 127.0;
                i += 1;
                st.bulge(dx, dy, bl);
                st.tick()?;
            },
            0x0e => i += 1 + operands(font, bytes, i),
            _ => {}
        }
    }
    Ok(())
}

/// `glyphStrokes(font, code)`: the strokes of a shape code in the font's own units from (0, 0); None when the font has no such code.
pub fn glyph_strokes(font: &ShxFont, code: u32) -> Option<Rc<Glyph>> {
    if let Some(c) = font.cache.borrow().get(&code) {
        return c.clone();
    }
    let g = font.shapes.get(&code).map(|data| {
        let mut st = St::new(0);
        match run(font, data, &mut st, 0) {
            Ok(()) => {
                Rc::new(Glyph { strokes: st.strokes.into_iter().filter(|s| s.len() >= 4).collect(), end_x: st.x, end_y: st.y, bad: None })
            }
            Err(e) => Rc::new(Glyph { strokes: Vec::new(), end_x: 0.0, end_y: 0.0, bad: Some(e.0) }),
        }
    });
    font.cache.borrow_mut().insert(code, g.clone());
    g
}

fn cp1252_back(cp: u32) -> Option<u32> {
    Some(match cp {
        0x20ac => 0x80,
        0x201a => 0x82,
        0x0192 => 0x83,
        0x201e => 0x84,
        0x2026 => 0x85,
        0x2020 => 0x86,
        0x2021 => 0x87,
        0x02c6 => 0x88,
        0x2030 => 0x89,
        0x0160 => 0x8a,
        0x2039 => 0x8b,
        0x0152 => 0x8c,
        0x017d => 0x8e,
        0x2018 => 0x91,
        0x2019 => 0x92,
        0x201c => 0x93,
        0x201d => 0x94,
        0x2022 => 0x95,
        0x2013 => 0x96,
        0x2014 => 0x97,
        0x02dc => 0x98,
        0x2122 => 0x99,
        0x0161 => 0x9a,
        0x203a => 0x9b,
        0x0153 => 0x9c,
        0x017e => 0x9e,
        0x0178 => 0x9f,
        _ => return None,
    })
}
fn other_place(cp: u32) -> &'static [u32] {
    match cp {
        0xb0 => &[127],
        0xb1 => &[128],
        0x2300 => &[0x2205, 129],
        0x2205 => &[0x2300, 129],
        0xa0 => &[32],
        0x2212 => &[45],
        _ => &[],
    }
}
/// A character -> the font's code: the code point when the font has it; else a Windows-1252 code for the characters above 0x7F; else
/// the place an old 8-bit font keeps a sign at (degree 127, plus-minus 128, diameter 129).
pub fn default_code(font: &ShxFont, ch: char) -> u32 {
    let cp = u32::from(ch);
    if font.shapes.contains_key(&cp) {
        return cp;
    }
    if let Some(w) = cp1252_back(cp).filter(|w| font.shapes.contains_key(w)) {
        return w;
    }
    for c in other_place(cp) {
        if font.shapes.contains_key(c) {
            return *c;
        }
    }
    cp
}

/// A character's shape code in a font (`opts.codeOf`).
pub type CodeOf<'a> = &'a dyn Fn(&ShxFont, char) -> u32;

/// Options of [`char_glyph`] and the text functions (`o` in the JS).
#[derive(Default, Clone, Copy)]
pub struct ShxOpts<'a> {
    /// a font for codes this one lacks (a big font)
    pub fallback: Option<&'a ShxFont>,
    /// an own code map (`codeOf`); the glyph cache is not used with one
    pub code_of: Option<CodeOf<'a>>,
    pub reverse: bool,
    pub width_only: bool,
}

fn pick<'a>(font: &'a ShxFont, ch: char, o: &ShxOpts<'a>) -> Option<(Rc<Glyph>, &'a ShxFont)> {
    let code_of = |f: &ShxFont| o.code_of.map_or_else(|| default_code(f, ch), |c| c(f, ch));
    if let Some(g) = glyph_strokes(font, code_of(font)) {
        return Some((g, font));
    }
    if let Some(fb) = o.fallback
        && let Some(g) = glyph_strokes(fb, code_of(fb))
    {
        return Some((g, fb));
    }
    None
}
fn scale_of(font: &ShxFont) -> f64 {
    1.0 / if font.above > 0 { f64::from(font.above) } else { 1.0 }
}
fn is_blank(ch: char) -> bool {
    ch == ' ' || ch == '\t' || ch == '\u{a0}'
}

/// `charGlyph(font, ch, o)`: the glyph a character is drawn with: its strokes in font units and the scale that makes the font's
/// capitals 1 high, or None. A blank is the font's own space; a character neither the font nor its big font has is drawn as the
/// font's question mark (None only for a font without one). Kept per font and character while no own `code_of` is given and no
/// fallback font is beside it.
pub fn char_glyph(font: &ShxFont, ch: char, o: &ShxOpts) -> Option<CharGlyph> {
    let keep = o.code_of.is_none() && o.fallback.is_none();
    if keep && let Some(c) = font.chars.borrow().get(&ch) {
        return c.clone();
    }
    let blank = is_blank(ch);
    let mut r = pick(font, if blank { ' ' } else { ch }, o);
    let mut missing = false;
    if r.is_none() && !blank {
        r = pick(font, '?', o);
        missing = true;
    }
    let out = r.map(|(g, f)| CharGlyph { g, k: scale_of(f), missing });
    if keep {
        font.chars.borrow_mut().insert(ch, out.clone());
    }
    out
}

/// A blank's or a missing character's room in a font that has no shape for it, in text heights.
const NO_SPACE: f64 = 0.5;
const NO_GLYPH: f64 = 0.6;

/// The result of [`text_strokes`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextStrokes {
    pub strokes: Vec<Vec<f64>>,
    pub advance: f64,
    pub missing: usize,
}
/// `textStrokes(font, text, h, o)`: the text's strokes from its start point on the baseline, in drawing units for capitals `h` high.
pub fn text_strokes(font: &ShxFont, text: &str, h: f64, o: &ShxOpts) -> TextStrokes {
    let mut chars: Vec<char> = text.chars().collect();
    if o.reverse {
        chars.reverse();
    }
    let mut strokes = Vec::new();
    let (mut x, mut missing) = (0.0, 0usize);
    for ch in chars {
        let Some(c) = char_glyph(font, ch, o) else {
            if is_blank(ch) {
                x += h * NO_SPACE;
            } else {
                missing += 1;
                x += h * NO_GLYPH;
            }
            continue;
        };
        if c.missing {
            missing += 1;
        }
        let kk = h * c.k;
        if !o.width_only {
            for s in &c.g.strokes {
                let mut out = vec![0.0; s.len()];
                let mut i = 0;
                while i + 1 < s.len() {
                    let w_ = x + at(s, i) * kk;
                    put(&mut out, i, w_);
                    let w_ = at(s, i + 1) * kk;
                    put(&mut out, i + 1, w_);
                    i += 2;
                }
                strokes.push(out);
            }
        }
        x += c.g.end_x * kk;
    }
    TextStrokes { strokes, advance: x, missing }
}
/// `charAdvance(font, ch, o)`: a character's advance in text heights (the font's capitals 1 high).
pub fn char_advance(font: &ShxFont, ch: char, o: &ShxOpts) -> f64 {
    match char_glyph(font, ch, o) {
        Some(c) => c.g.end_x * c.k,
        None if is_blank(ch) => NO_SPACE,
        None => NO_GLYPH,
    }
}
/// `textAdvance(font, text, h, o)`
pub fn text_advance(font: &ShxFont, text: &str, h: f64, o: &ShxOpts) -> f64 {
    let mut w = 0.0;
    for ch in text.chars() {
        w += char_advance(font, ch, o);
    }
    w * h
}
