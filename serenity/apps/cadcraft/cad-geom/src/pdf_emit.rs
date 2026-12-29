//! pdf-emit.js (CadCraft 0.17.0, 0.7 D7.24): a PDF underlay's vector content as walk output calls, for plotting.
//!
//! [`emit_pdf`]: `vec` is a pdf-vector page ([`PageVec`]), `p` what walk.js hands `out.pdf` ([`PdfPlot`]: `m` takes page points
//! to output units, clip, alpha, mono, contrast), `out` the walk output. Lines, curves (8 chords each), fills and text; pictures
//! inside the PDF are not printed.

use cc_cad::entity::Entity;
use cc_cad::js;
use cc_geom::P2;
use serde_json::json;

use crate::geom::{FONT_EM, Prim, p};
use crate::jsmath::JsMath;
use crate::pdf_vector::{PageVec, PathOp};
use crate::walk::{Opts, WalkOut};
use crate::xclip::ClipOut;

const STEPS: u32 = 8;

/// What walk.js's `out.pdf` argument carries.
#[derive(Clone, Debug, Default)]
pub struct PdfPlot {
    /// page points to output units
    pub m: [f64; 6],
    /// the underlay's clip, x y x y ...
    pub clip: Option<Vec<f64>>,
    pub clipped: bool,
    pub alpha: Option<f64>,
    pub mono: bool,
    /// 0..100, 50 = as the file has it
    pub contrast: Option<f64>,
}

/// `/^#[0-9a-f]{6}$/i`
fn is_hex6(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b.first() == Some(&b'#') && b.iter().skip(1).all(u8::is_ascii_hexdigit)
}
fn channel(src: &str, i: usize) -> f64 {
    src.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map_or(f64::NAN, f64::from)
}

/// MW.1762: the plotted colour under the underlay's contrast, as the screen draws it: each channel is stretched about mid
/// grey by `0.5 + contrast / 100` (50 = as the file has it). Monochrome on screen is the colour's gray, stretched likewise.
pub fn contrasted(out: &str, p: &PdfPlot, hex: Option<&str>) -> String {
    let k = match p.contrast {
        Some(c) if c.is_finite() => 0.5 + c / 100.0,
        _ => 1.0,
    };
    if k == 1.0 {
        return out.to_string();
    }
    let mut src: &str = if out == "ink" { "#000000" } else { out };
    if p.mono
        && let Some(h) = hex.filter(|h| is_hex6(h))
    {
        src = h;
    }
    if !is_hex6(src) {
        return out.to_string();
    }
    let mut c = [channel(src, 1), channel(src, 3), channel(src, 5)];
    if p.mono {
        let g = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        c = [g, g, g];
    }
    if c.iter().all(|v| *v == 255.0) {
        return out.to_string();
    }
    let mut res = String::from("#");
    for v in c {
        let r = js::round(js::max(0.0, js::min(255.0, (v - 127.5) * k + 127.5)));
        // r is 0..=255 or NaN; NaN prints as "NaN" padded, as toString(16) does
        if r.is_nan() {
            res.push_str("NaN");
        } else {
            res.push_str(&format!("{:02x}", r as u32));
        }
    }
    if res == "#000000" { "ink".to_string() } else { res }
}

/// `emitPdf(vec, p, out)`.
pub fn emit_pdf(vec: &PageVec, pl: &PdfPlot, out0: &mut dyn WalkOut) {
    let m = pl.m;
    let xf = |x: f64, y: f64| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
    let kk = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
    let k = if kk == 0.0 || kk.is_nan() { 1.0 } else { kk };
    let rot0 = m[1].jatan2(m[0]);
    let poly: Option<Vec<P2>> = match &pl.clip {
        Some(c) if pl.clipped && c.len() >= 6 => {
            let mut v: Vec<P2> = Vec::new();
            for (i, x) in c.iter().enumerate() {
                if i % 2 == 0 {
                    v.push(p(*x, 0.0));
                } else if let Some(l) = v.last_mut() {
                    *l = p(l.x, *x);
                }
            }
            Some(v)
        }
        _ => None,
    };
    let mut clipped;
    let out: &mut dyn WalkOut = match poly {
        Some(poly) => {
            clipped = ClipOut { out: out0, poly };
            &mut clipped
        }
        None => out0,
    };
    let o = Some(Opts { alpha: Some(pl.alpha.unwrap_or(1.0)), wipe: false });
    let base = |hex: Option<&str>| -> String {
        match hex {
            Some(h) if !pl.mono && !h.is_empty() && h != "#000000" && h != "#ffffff" => h.to_string(),
            _ => "ink".to_string(),
        }
    };
    let col = |hex: Option<&str>| contrasted(&base(hex), pl, hex);
    for sh in &vec.shapes {
        if sh.shade.is_some() {
            continue; // a shaded area (`sh`): only PDFIMPORT draws it (as a gradient)
        }
        let mut strokes: Vec<Prim> = Vec::new();
        let mut loops: Vec<Vec<f64>> = Vec::new();
        let fill = sh.fill.as_deref().filter(|s| !s.is_empty());
        let stroke = sh.stroke.as_deref().filter(|s| !s.is_empty());
        for sub in &sh.subs {
            let mut ring: Vec<f64> = Vec::new();
            let (mut px, mut py) = (0.0, 0.0);
            for op in &sub.ops {
                match op {
                    PathOp::M(x, y) | PathOp::L(x, y) => {
                        px = *x;
                        py = *y;
                        let (a, b) = xf(px, py);
                        ring.push(a);
                        ring.push(b);
                    }
                    PathOp::C(x1, y1, x2, y2, x3, y3) => {
                        for s in 1..=STEPS {
                            let t = f64::from(s) / f64::from(STEPS);
                            let u = 1.0 - t;
                            let x = u * u * u * px + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x3;
                            let y = u * u * u * py + 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t * y3;
                            let (a, b) = xf(x, y);
                            ring.push(a);
                            ring.push(b);
                        }
                        px = *x3;
                        py = *y3;
                    }
                }
            }
            if ring.len() < 4 {
                continue;
            }
            if fill.is_some() && ring.len() >= 6 {
                loops.push(ring.clone());
            }
            if stroke.is_some() {
                let mut i = 0;
                while i + 3 < ring.len() {
                    let g = |j: usize| ring.get(j).copied().unwrap_or(f64::NAN);
                    strokes.push(Prim::l(g(i), g(i + 1), g(i + 2), g(i + 3)));
                    i += 2;
                }
                if sub.closed && ring.len() >= 6 {
                    let n = ring.len();
                    let g = |j: usize| ring.get(j).copied().unwrap_or(f64::NAN);
                    strokes.push(Prim::l(g(n - 2), g(n - 1), g(0), g(1)));
                }
            }
        }
        if !loops.is_empty() {
            out.fill(&col(fill), loops, true, o);
        }
        if !strokes.is_empty() {
            out.stroke(&col(stroke), strokes, js::max(0.05, sh.lw * k), o);
        }
    }
    for tx in &vec.texts {
        let (x, y) = xf(tx.x, tx.y);
        let two_pi = 2.0 * std::f64::consts::PI;
        let rot = (((tx.rot + rot0) % two_pi) + two_pi) % two_pi;
        let e: Entity = Entity::from_value(
            &json!({"type": "text", "x": x, "y": y, "h": tx.h * k / FONT_EM, "rot": rot, "s": tx.s, "ha": "left", "va": "baseline", "layer": "0"}),
        );
        out.text(&col(None), &e, o);
    }
}
