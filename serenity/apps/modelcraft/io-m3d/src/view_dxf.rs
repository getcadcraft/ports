//! io/view-dxf.js (0.16): a line drawing of the view (view-svg.js's `drawing`) as DXF R12 with a layer and a linetype per
//! kind: OUTLINE, CREASE, HIDDEN, CUT (lines) and FILL (solid triangles and hatch lines). A parallel view is written at full
//! size (the page millimetres times the scale) in the model's unit; a perspective view in page size. 64-bit.
//!
//! Errors are the JavaScript's own TypeError texts where it would throw: a pen with a style that is not `solid`, `dashed` or
//! `dotted`; a fill without loops; a hatch without a colour.

use crate::formats_small::parse_int16;
use crate::view_cut::{area2, inside_loop};
use crate::view_svg::Drawing;
use cc_m3d::earcut::earcut;
use cc_m3d::js;

type Res<T> = Result<T, String>;

fn df(x: f64) -> String {
    let v: f64 = js::to_fixed(x, 9).parse().unwrap_or(f64::NAN);
    js::num_str(if v.is_nan() || v == 0.0 { 0.0 } else { v })
}

const BASIC: [[f64; 3]; 9] = [
    [255.0, 0.0, 0.0],
    [255.0, 255.0, 0.0],
    [0.0, 255.0, 0.0],
    [0.0, 255.0, 255.0],
    [0.0, 0.0, 255.0],
    [255.0, 0.0, 255.0],
    [0.0, 0.0, 0.0],
    [128.0, 128.0, 128.0],
    [192.0, 192.0, 192.0],
];

/// `aci(hex)`: the nearest of the nine basic AutoCAD colours (7 when the text is no colour).
pub fn aci(hex: &str) -> f64 {
    let u: Vec<u16> = hex.encode_utf16().collect();
    let part = |k: usize| String::from_utf16_lossy(u.get(k..(k + 2).min(u.len())).unwrap_or(&[]));
    let c = [parse_int16(&part(1)), parse_int16(&part(3)), parse_int16(&part(5))];
    let (mut best, mut d) = (7.0, f64::INFINITY);
    for (i, b) in BASIC.iter().enumerate() {
        let e = (b[0] - c[0]).powi(2) + (b[1] - c[1]).powi(2) + (b[2] - c[2]).powi(2);
        if e < d {
            d = e;
            best = (i + 1) as f64;
        }
    }
    best
}

fn linetype(style: &str) -> Option<(&'static str, &'static str, &'static [f64])> {
    match style {
        "solid" | "" => Some(("CONTINUOUS", "Solid line", &[])),
        "dashed" => Some(("DASHED", "Dashed __ __ __", &[1.5, -1.0])),
        "dotted" => Some(("DOTTED", "Dotted . . . .", &[0.2, -0.8])),
        _ => None,
    }
}

/// A point just inside a loop's first edge.
fn mid(lp: &[[f64; 2]]) -> Res<[f64; 2]> {
    let (Some(a), Some(b)) = (lp.first(), lp.get(1)) else { return Err("Cannot read properties of undefined (reading '0')".into()) };
    let l = js::or(js::hypot(&[b[0] - a[0], b[1] - a[1]]), 1.0);
    let s = if area2(lp) > 0.0 { 1e-4 } else { -1e-4 };
    Ok([(a[0] + b[0]) / 2.0 - ((b[1] - a[1]) / l) * s, (a[1] + b[1]) / 2.0 + ((b[0] - a[0]) / l) * s])
}

struct Out(Vec<String>);
impl Out {
    fn w(&mut self, c: f64, v: impl Into<String>) {
        self.0.push(js::num_str(c));
        self.0.push(v.into());
    }
}

/// `drawingDxf(drawing, { units })`: `units` is `m`, `mm`, `cm`, `in` or `ft-in` (anything else is `m`).
pub fn drawing_dxf(dw: &Drawing, units: &str) -> Res<String> {
    let (per_mm, insunits, metric) = match units {
        "ft-in" | "in" => (1.0 / 25.4, 1.0, 0.0),
        "mm" => (1.0, 4.0, 1.0),
        "cm" => (0.1, 5.0, 1.0),
        _ => (0.001, 6.0, 1.0),
    };
    let sc = if dw.scale.is_nan() || dw.scale == 0.0 { 1.0 } else { dw.scale };
    let k = per_mm * sc;
    let h = dw.height;
    let xs = |x: f64| df(x * k);
    let ys = |y: f64| df((h - y) * k);
    let mut o = Out(Vec::new());
    let n = js::num_str;
    let layers: [(&str, &str); 5] = [("OUTLINE", "outline"), ("CREASE", "crease"), ("HIDDEN", "hidden"), ("CUT", "cut"), ("FILL", "fill")];
    o.w(0.0, "SECTION");
    o.w(2.0, "HEADER");
    o.w(9.0, "$ACADVER");
    o.w(1.0, "AC1009");
    o.w(9.0, "$INSUNITS");
    o.w(70.0, n(insunits));
    o.w(9.0, "$MEASUREMENT");
    o.w(70.0, n(metric));
    o.w(9.0, "$LTSCALE");
    o.w(40.0, df(sc * per_mm * 2.0));
    o.w(0.0, "ENDSEC");
    o.w(0.0, "SECTION");
    o.w(2.0, "TABLES");
    o.w(0.0, "TABLE");
    o.w(2.0, "LTYPE");
    o.w(70.0, "3");
    for style in ["solid", "dashed", "dotted"] {
        let Some((name, desc, dash)) = linetype(style) else { continue };
        o.w(0.0, "LTYPE");
        o.w(2.0, name);
        o.w(70.0, "0");
        o.w(3.0, desc);
        o.w(72.0, "65");
        o.w(73.0, n(dash.len() as f64));
        o.w(40.0, df(dash.iter().fold(0.0, |a, d| a + d.abs())));
        for d in dash {
            o.w(49.0, df(*d));
        }
    }
    o.w(0.0, "ENDTAB");
    o.w(0.0, "TABLE");
    o.w(2.0, "LAYER");
    o.w(70.0, n(layers.len() as f64));
    for (name, kind) in layers {
        let (color, style, pw) = match kind {
            "fill" => (dw.pens.fill_color.as_str(), "solid", 0.0),
            "outline" => (dw.pens.outline.color.as_str(), dw.pens.outline.style.as_str(), dw.pens.outline.w),
            "crease" => (dw.pens.crease.color.as_str(), dw.pens.crease.style.as_str(), dw.pens.crease.w),
            "hidden" => (dw.pens.hidden.color.as_str(), dw.pens.hidden.style.as_str(), dw.pens.hidden.w),
            _ => (dw.pens.cut.color.as_str(), dw.pens.cut.style.as_str(), dw.pens.cut.w),
        };
        let Some((lt, _, _)) = linetype(style) else { return Err("Cannot read properties of undefined (reading '0')".into()) };
        o.w(0.0, "LAYER");
        o.w(2.0, name);
        o.w(70.0, "0");
        o.w(62.0, n(aci(color)));
        o.w(6.0, lt);
        if pw != 0.0 && !pw.is_nan() {
            o.w(370.0, n(js::round(pw * 100.0)));
        }
    }
    o.w(0.0, "ENDTAB");
    o.w(0.0, "ENDSEC");
    o.w(0.0, "SECTION");
    o.w(2.0, "ENTITIES");
    let line = |o: &mut Out, layer: &str, s: &[f64; 4], color: Option<f64>| {
        o.w(0.0, "LINE");
        o.w(8.0, layer);
        if let Some(c) = color {
            o.w(62.0, n(c));
        }
        o.w(10.0, xs(s[0]));
        o.w(20.0, ys(s[1]));
        o.w(30.0, "0");
        o.w(11.0, xs(s[2]));
        o.w(21.0, ys(s[3]));
        o.w(31.0, "0");
    };
    let solid = |o: &mut Out, a: [f64; 2], b: [f64; 2], c: [f64; 2], color: f64| {
        o.w(0.0, "SOLID");
        o.w(8.0, "FILL");
        o.w(62.0, n(color));
        for (i, p) in [a, b, c, c].iter().enumerate() {
            o.w(10.0 + i as f64, xs(p[0]));
            o.w(20.0 + i as f64, ys(p[1]));
            o.w(30.0 + i as f64, "0");
        }
    };
    for g in &dw.fills {
        // the cap outlines of one object, holes put back with the loop round them (a hatched cut keeps its paper clear)
        if g.kind.as_deref().is_none_or(|k| k.is_empty() || k == "solid") {
            for p in &g.paths {
                let mut outer: Vec<&Vec<[f64; 2]>> = p.loops.iter().collect();
                js::sort_by(&mut outer, |a, b| area2(b).abs() - area2(a).abs());
                let Some(first) = outer.first() else { return Err("Cannot read properties of undefined (reading 'length')".into()) };
                let mut holes: Vec<usize> = Vec::new();
                for (hi, hole) in outer.iter().enumerate().skip(1) {
                    if inside_loop(first, mid(hole)?) {
                        holes.push(hi);
                    }
                }
                let mut pts: Vec<[f64; 2]> = first.to_vec();
                let mut at: Vec<usize> = Vec::new();
                for hi in &holes {
                    at.push(pts.len());
                    pts.extend_from_slice(outer[*hi]);
                }
                let flat: Vec<f64> = pts.iter().flat_map(|q| [q[0], q[1]]).collect();
                let col = aci(&p.color);
                for t in earcut(&flat, &at).as_chunks::<3>().0 {
                    solid(&mut o, pts[t[0]], pts[t[1]], pts[t[2]], col);
                }
                for (oi, other) in outer.iter().enumerate().skip(1) {
                    if holes.contains(&oi) {
                        continue;
                    }
                    let f2: Vec<f64> = other.iter().flat_map(|q| [q[0], q[1]]).collect();
                    for t in earcut(&f2, &[]).as_chunks::<3>().0 {
                        solid(&mut o, other[t[0]], other[t[1]], other[t[2]], col);
                    }
                }
            }
        }
        for s in &g.hatch {
            let Some(hc) = g.hatch_color.as_deref() else { return Err("Cannot read properties of null (reading 'slice')".into()) };
            line(&mut o, "FILL", s, Some(aci(hc)));
        }
    }
    for (name, kind) in layers {
        let lines = match kind {
            "outline" => &dw.outline,
            "crease" => &dw.crease,
            "hidden" => &dw.hidden,
            "cut" => &dw.cut,
            _ => continue,
        };
        for g in lines {
            for s in &g.segs {
                line(&mut o, name, s, None);
            }
        }
    }
    o.w(0.0, "ENDSEC");
    o.w(0.0, "EOF");
    Ok(o.0.join("\r\n") + "\r\n")
}
