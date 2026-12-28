//! glyph-paths.js (CadCraft 0.17.0, VX.8, api.text.outlines): a TrueType face's letters as outlines in drawing units.
//!
//! The contours come from the font's `glyf` reader (dwf.js `glyphOutline`: contours of `[x, y, onCurve]` in font units), the line
//! positions from the text layout. The face is the [`Face`] trait: the reader of the font file itself is not part of this module.

use crate::jsmath::JsMath;

/// One contour point: x, y (font units), on the curve (1) or not (0).
pub type Pt3 = [f64; 3];
/// A drawing point.
pub type Pt = [f64; 2];

fn at(c: &[Pt3], i: usize) -> Pt3 {
    c.get(i).copied().unwrap_or([f64::NAN, f64::NAN, 0.0])
}
fn on(q: &Pt3) -> bool {
    q[2] != 0.0 && !q[2].is_nan()
}

/// One contour of `[x, y, onCurve]` in font units, curves cut into `steps` pieces, `f(x, y)` → the drawing point.
pub fn flatten_contour(contour: &[Pt3], f: &dyn Fn(f64, f64) -> Pt, steps: u32) -> Vec<Pt> {
    let n = contour.len();
    if n < 2 {
        return Vec::new();
    }
    let mut start = contour.iter().position(on);
    let mut seq: Vec<Pt3> = Vec::new();
    if start.is_none() {
        // no point on the curve: the middle of the first two is where it starts
        let (a, b) = (at(contour, 0), at(contour, 1));
        seq.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, 1.0]);
        start = Some(1);
    }
    let start = start.unwrap_or(1);
    for i in 0..n {
        seq.push(at(contour, (start + i) % n));
    }
    let m = seq.len();
    let sq = |i: usize| at(&seq, i % m);
    let mut out: Vec<Pt> = vec![f(sq(0)[0], sq(0)[1])];
    let mut cur = sq(0);
    let mut i = 1;
    while i <= m {
        let q = sq(i);
        if on(&q) {
            if !on(&sq(i - 1)) {
                i += 1;
                continue;
            }
            if i < m {
                out.push(f(q[0], q[1]));
            }
            cur = q;
        } else {
            let nx = sq(i + 1);
            let end = if on(&nx) { nx } else { [(q[0] + nx[0]) / 2.0, (q[1] + nx[1]) / 2.0, 1.0] };
            for k in 1..=steps {
                let t = f64::from(k) / f64::from(steps);
                let u = 1.0 - t;
                out.push(f(u * u * cur[0] + 2.0 * u * t * q[0] + t * t * end[0], u * u * cur[1] + 2.0 * u * t * q[1] + t * t * end[1]));
            }
            cur = end;
            if on(&nx) {
                i += 1;
            }
        }
        i += 1;
    }
    if out.len() > 1
        && let (Some(a), Some(b)) = (out.first(), out.last())
        && (a[0] - b[0]).abs() < 1e-12
        && (a[1] - b[1]).abs() < 1e-12
    {
        out.pop();
    }
    out
}

/// A TrueType face (pdf-textfont.js `loadStyleFont` + dwf.js `glyphOutline`).
pub trait Face {
    fn units_per_em(&self) -> f64;
    /// The glyph of a code point (0 = none).
    fn glyph(&self, cp: u32) -> u32;
    /// The advance of a glyph, in font units.
    fn advance(&self, gid: u32) -> f64;
    /// The contours of a glyph, in font units.
    fn outline(&self, gid: u32) -> Vec<Vec<Pt3>>;
}

/// A run of a rich-text line.
#[derive(Clone, Debug, Default)]
pub struct RunIn {
    pub tab: bool,
    pub stack: bool,
    pub text: String,
    pub x: f64,
    /// `hf` (0 or none: 1)
    pub hf: Option<f64>,
    /// the run's font's width factor `st.w` (0 or none: 1)
    pub w: Option<f64>,
}
/// What `ttfTextPaths` reads of `textLayout(te)`.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub lines: Vec<String>,
    pub widths: Vec<f64>,
    pub baselines: Vec<f64>,
    pub runs: Option<Vec<Vec<RunIn>>>,
    pub dx: Option<Vec<f64>>,
}
/// What it reads of the text object.
#[derive(Clone, Debug, Default)]
pub struct TextIn {
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub rot: Option<f64>,
    pub obl: Option<f64>,
    pub wf: Option<f64>,
    pub ha: Option<String>,
}
/// One glyph outline.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphPath {
    pub points: Vec<Pt>,
    pub glyph: usize,
    pub ch: char,
}

fn or1(v: Option<f64>) -> f64 {
    match v {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 1.0,
    }
}
fn or0(v: Option<f64>) -> f64 {
    match v {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 0.0,
    }
}
/// geom.js `lineLeft`.
fn line_left(lay: &Layout, i: usize, te: &TextIn) -> f64 {
    let w = lay.widths.get(i).copied().unwrap_or(0.0);
    let base = match te.ha.as_deref() {
        Some("center") => -w / 2.0,
        Some("right") => -w,
        _ => 0.0,
    };
    base + lay.dx.as_ref().map_or(0.0, |d| or0(d.get(i).copied()))
}

/// `ttfTextPaths(font, te, lay, { steps, size })`.
pub fn ttf_text_paths(font: &dyn Face, te: &TextIn, lay: &Layout, steps: u32, size: f64) -> Vec<GlyphPath> {
    let rot = or0(te.rot);
    let (co, si) = (rot.jcos(), rot.jsin());
    let tan = or0(te.obl).jtan();
    let wf = or1(te.wf);
    let mut paths: Vec<GlyphPath> = Vec::new();
    let mut glyph = 0usize;
    let mut run = |s: &str, x0: f64, base: f64, h: f64, wfac: f64| {
        let k = h * size / font.units_per_em();
        let mut x = x0;
        for ch in s.chars() {
            let gid = font.glyph(ch as u32);
            let place = |fx: f64, fy: f64| -> Pt {
                let gy = fy * k;
                let lx = x + (fx * k + gy * tan) * wf * wfac;
                let ly = base + gy;
                [te.x + lx * co - ly * si, te.y + lx * si + ly * co]
            };
            if gid != 0 && !(ch.is_whitespace() || ch == '\u{feff}') {
                for c in font.outline(gid) {
                    let pts = flatten_contour(&c, &place, steps);
                    if pts.len() > 2 {
                        paths.push(GlyphPath { points: pts, glyph, ch });
                    }
                }
            }
            x += font.advance(gid) * k * wf * wfac;
            glyph += 1;
        }
    };
    for (i, line) in lay.lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let x0 = line_left(lay, i, te);
        let base = lay.baselines.get(i).copied().unwrap_or(f64::NAN);
        match &lay.runs {
            Some(runs) => {
                for r in runs.get(i).map_or(&[][..], Vec::as_slice) {
                    if !r.tab && !r.stack && !r.text.is_empty() {
                        run(&r.text, x0 + r.x, base, te.h * or1(r.hf), or1(r.w));
                    }
                }
            }
            None => run(line, x0, base, te.h, 1.0),
        }
    }
    paths
}
