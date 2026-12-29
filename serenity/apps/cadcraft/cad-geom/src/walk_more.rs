//! walk.js (0.17.0), the helpers of the walk that `walk.rs` did not carry: [`poly_wide`], the wide polyline with a linetype and
//! its corners ([`poly_bands_dashed`]), [`clockwise`], [`mm2`], [`vp_lt_scale`] (PSLTSCALE), [`by_layer_runs`] (`\C256;`),
//! [`too_small`] (the simplified preview's cull) and [`pdf_out`] (an underlay's frame).
//!
//! `setShxHook` installs a callback in a module-level variable (the SHX text hook of shx-text.js): the Rust text path takes
//! its font source as an argument (`shx_text.rs`), so nothing of it is kept here. `walkSteps` is the same walk as `walk` run in
//! slices (slices.js, `runNow`): `walk::walk` is its all-at-once run.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::block_box::block_box;
use crate::geom::{M, Prim, m_apply, poly_prims, tx_prim};
use crate::jsmath::JsMath;
use crate::linetypes::{Mark, SpanMark, dash_spans, pattern_of, piece, point_on};
use crate::pick::{empty_bounds, valid_bounds};
use cc_cad::Doc;
use cc_cad::doc::Block;
use cc_cad::entity::{Entity, Geo, Obj};
use cc_cad::js;
use serde_json::Value;

const TAU: f64 = std::f64::consts::TAU;

/// `polyWide(e)`: has this polyline any width (a global one, or a segment's)?
pub fn poly_wide(e: &Entity) -> bool {
    if e.num("w").is_some_and(|w| w.is_finite() && w > 0.0) {
        return true;
    }
    match &e.geo {
        Geo::Poly(pl) => pl.pts.iter().any(|p| p.num("sw").is_some_and(|v| v > 0.0) || p.num("ew").is_some_and(|v| v > 0.0)),
        _ => false,
    }
}

/// `clockwise(l)`: a ring [x, y, …] turned clockwise (negative area), so rings filled together add up instead of cancelling.
pub fn clockwise(l: &[f64]) -> Vec<f64> {
    let mut a = 0.0;
    let mut i = 0;
    while i + 3 < l.len() {
        a += l[i] * l[i + 3] - l[i + 2] * l[i + 1];
        i += 2;
    }
    if a <= 0.0 {
        return l.to_vec();
    }
    let mut out = Vec::with_capacity(l.len());
    let mut i = l.len() as isize - 2;
    while i >= 0 {
        out.push(l[i as usize]);
        out.push(l[i as usize + 1]);
        i -= 2;
    }
    out
}

/// `mm2(ps, m)`: the primitives through a matrix (as they are without one).
pub fn mm2(ps: &[Prim], m: Option<&M>) -> Vec<Prim> {
    match m {
        Some(m) => ps.iter().flat_map(|q| tx_prim(q, m)).collect(),
        None => ps.to_vec(),
    }
}

/// The linetype a wide polyline is laid out with: `{ pattern, scale, each, at, marks }` of `dashSpans`.
#[derive(Clone, Debug, PartialEq)]
pub struct PolyDash {
    pub pattern: Vec<f64>,
    pub scale: f64,
    /// every segment is a run of its own (PLINEGEN off)
    pub each: bool,
    /// the pattern elements whose ends are wanted (those that carry a shape or a text)
    pub at: Vec<usize>,
}

/// What `polyBands` makes: filled bands as rings [x, y, …], the primitives of the segments without width, and the places of a
/// complex linetype's shapes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct PolyBands {
    pub loops: Vec<Vec<f64>>,
    pub plain: Vec<Prim>,
    pub marks: Vec<Mark>,
}

struct Seg {
    p: Option<Prim>,
    ws: f64,
    we: f64,
    wide: bool,
    len: f64,
    dlen: Option<f64>,
    sweep: f64,
    ccw: bool,
    nx: f64,
    ny: f64,
}
impl Seg {
    /// The point at fraction t of the segment with its unit normal (left side).
    fn at(&self, t: f64) -> Option<[f64; 5]> {
        let p = self.p.as_ref()?;
        if p.is_l() {
            return Some([p.x1 + (p.x2 - p.x1) * t, p.y1 + (p.y2 - p.y1) * t, self.nx, self.ny, t]);
        }
        let ang = if self.ccw { p.a0 + self.sweep * t } else { p.a1 - self.sweep * t };
        let (cx, cy) = (ang.jcos(), ang.jsin());
        Some([p.cx + p.r * cx, p.cy + p.r * cy, if self.ccw { -cx } else { cx }, if self.ccw { -cy } else { cy }, t])
    }
}

struct End {
    x: f64,
    y: f64,
    tx: f64,
    ty: f64,
    h: f64,
}

/// `polyBands(e, dash)`: a polyline's widths (global `w`, per segment `sw` / `ew`) → bands, or None when it has no width at all.
/// Arcs (bulges) are followed in steps of at most 10°, the width changing evenly along each segment. With a `dash` the
/// linetype's pattern is laid along the polyline's own line and every dash is a band of its own, cut square across; the
/// segments without width come out as their dashes. Where one wide segment meets the next the gap on the outside is filled to a
/// mitre, or cut straight across when that is too far out.
pub fn poly_bands_dashed(e: &Entity, dash: Option<&PolyDash>) -> Option<PolyBands> {
    let Geo::Poly(pl) = &e.geo else { return None };
    let pts = &pl.pts;
    let g = e.num("w").filter(|w| w.is_finite() && *w > 0.0).unwrap_or(0.0);
    if g == 0.0 && !pts.iter().any(|q| q.num("sw").is_some_and(|v| v > 0.0) || q.num("ew").is_some_and(|v| v > 0.0)) {
        return None;
    }
    let n = pts.len();
    let closed = pl.is_closed();
    let segs = if closed { n } else { n.saturating_sub(1) };
    let mut out = PolyBands::default();
    let mut s: Vec<Seg> = Vec::new();
    for i in 0..segs {
        let (Some(a), Some(q)) = (pts.get(i), pts.get((i + 1) % n)) else { continue };
        let ws = a.num("sw").filter(|v| v.is_finite()).unwrap_or(g);
        let we = a.num("ew").filter(|v| v.is_finite()).unwrap_or(g);
        let p =
            poly_prims(&[cc_cad::Vertex::new(a.x, a.y, a.bulge()), cc_cad::Vertex { x: q.x, y: q.y, b: None, extra: Obj::new() }], false)
                .into_iter()
                .next();
        let mut sg =
            Seg { p, ws, we, wide: ws > 0.0 || we > 0.0, len: 0.0, dlen: None, sweep: 0.0, ccw: a.bulge() > 0.0, nx: 0.0, ny: 0.0 };
        if let Some(pr) = &sg.p {
            if pr.is_l() {
                let l = js::hypot(pr.x2 - pr.x1, pr.y2 - pr.y1);
                if l > 1e-12 {
                    sg.len = l;
                    sg.nx = -(pr.y2 - pr.y1) / l;
                    sg.ny = (pr.x2 - pr.x1) / l;
                }
            } else {
                sg.sweep = js::or(Some((pr.a1 - pr.a0 + TAU) % TAU), TAU);
                sg.len = if pr.r * sg.sweep > 1e-12 { pr.r * sg.sweep } else { 0.0 };
                if sg.len != 0.0 && sg.wide {
                    sg.dlen = Some((pr.r + (ws + we) / 4.0) * sg.sweep);
                }
            }
        }
        s.push(sg);
    }
    // the dashes of the linetype: per segment, the parts [f0, f1] that are drawn (None = no pattern: every segment whole)
    let mut parts: Option<Vec<Vec<[f64; 2]>>> = None;
    if let Some(d) = dash {
        {
            let lens: Vec<f64> = s.iter().map(|sg| sg.dlen.filter(|v| *v != 0.0).unwrap_or(sg.len)).collect();
            let mut sm: Vec<SpanMark> = Vec::new();
            if let Some(sp) = dash_spans(&lens, Some(&d.pattern), d.scale, d.each, &d.at, &mut sm) {
                let mut pp: Vec<Vec<[f64; 2]>> = s.iter().map(|_| Vec::new()).collect();
                for x in sp {
                    if let Some(l) = pp.get_mut(x.i) {
                        l.push([x.f0, x.f1]);
                    }
                }
                for m in sm {
                    if let Some(p) = s.get(m.i).and_then(|sg| sg.p.as_ref()) {
                        let (x, y, a) = point_on(p, m.f);
                        out.marks.push(Mark { el: m.el, x, y, a });
                    }
                }
                parts = Some(pp);
            }
        }
    }
    let whole = [[0.0, 1.0]];
    let mut ends: Vec<(usize, End, End)> = Vec::new();
    for i in 0..segs.min(s.len()) {
        let sg = &s[i];
        let Some(p) = sg.p.as_ref() else { continue };
        if !sg.wide {
            match &parts {
                None => out.plain.push(*p),
                Some(pp) => {
                    for [f0, f1] in &pp[i] {
                        out.plain.push(if *f0 <= 0.0 && *f1 >= 1.0 { *p } else { piece(p, *f0, *f1) });
                    }
                }
            }
            continue;
        }
        if sg.len == 0.0 {
            continue;
        }
        let list: &[[f64; 2]] = match &parts {
            Some(pp) => &pp[i],
            None => &whole,
        };
        for [f0, f1] in list {
            let mut along: Vec<[f64; 5]> = Vec::new();
            if p.is_l() {
                along.extend(sg.at(*f0));
                along.extend(sg.at(*f1));
            } else {
                let k = js::max(
                    if *f0 <= 0.0 && *f1 >= 1.0 { 2.0 } else { 1.0 },
                    (sg.sweep * (f1 - f0) / (std::f64::consts::PI / 18.0)).ceil(),
                );
                let k = if k.is_finite() && k > 0.0 { k as usize } else { 1 };
                for j in 0..=k {
                    along.extend(sg.at(f0 + (f1 - f0) * j as f64 / k as f64));
                }
            }
            let mut left: Vec<f64> = Vec::new();
            let mut right: Vec<f64> = Vec::new();
            for [x, y, nx, ny, t] in along {
                let h = (sg.ws + (sg.we - sg.ws) * t) / 2.0;
                left.push(x + nx * h);
                left.push(y + ny * h);
                right.splice(0..0, [x - nx * h, y - ny * h]);
            }
            let mut ring = left;
            ring.extend(right);
            if let (Some(&x), Some(&y)) = (ring.first(), ring.get(1)) {
                ring.push(x);
                ring.push(y);
            }
            out.loops.push(ring);
        }
        let (Some(f), Some(l)) = (sg.at(0.0), sg.at(1.0)) else { continue };
        let from0 = !list.is_empty() && list[0][0] <= 1e-9;
        let to1 = !list.is_empty() && list[list.len() - 1][1] >= 1.0 - 1e-9;
        ends.push((
            i,
            End { x: f[0], y: f[1], tx: f[3], ty: -f[2], h: if from0 { sg.ws / 2.0 } else { 0.0 } },
            End { x: l[0], y: l[1], tx: l[3], ty: -l[2], h: if to1 { sg.we / 2.0 } else { 0.0 } },
        ));
    }
    // 0.6.1 corners: where one wide segment meets the next
    for k in 0..ends.len() {
        let a_end = &ends[k].2;
        let b_start = if k + 1 < ends.len() {
            &ends[k + 1].1
        } else if closed && ends.len() > 1 {
            &ends[0].1
        } else {
            continue;
        };
        let (a, b) = (a_end, b_start);
        if !(a.h > 0.0) || !(b.h > 0.0) {
            continue;
        }
        if js::hypot(a.x - b.x, a.y - b.y) > 1e-9 * js::max(js::max(js::max(1.0, a.x.abs()), a.y.abs()), a.h) {
            continue;
        }
        let cross = a.tx * b.ty - a.ty * b.tx;
        let dot = a.tx * b.tx + a.ty * b.ty;
        if cross.abs() < 1e-9 && dot > 0.0 {
            continue;
        }
        let side = if cross > 0.0 { -1.0 } else { 1.0 };
        let p1 = (a.x - side * a.ty * a.h, a.y + side * a.tx * a.h);
        let p2 = (b.x - side * b.ty * b.h, b.y + side * b.tx * b.h);
        let mut x: Option<(f64, f64)> = None;
        if cross.abs() > 1e-9 {
            let sc = ((p2.0 - p1.0) * b.ty - (p2.1 - p1.1) * b.tx) / cross;
            let c = (p1.0 + sc * a.tx, p1.1 + sc * a.ty);
            if sc >= 0.0 && js::hypot(c.0 - a.x, c.1 - a.y) <= 10.0 * js::max(a.h, b.h) {
                x = Some(c);
            }
        }
        let mut wedge = match x {
            Some(c) => vec![a.x, a.y, p1.0, p1.1, c.0, c.1, p2.0, p2.1],
            None => vec![a.x, a.y, p1.0, p1.1, p2.0, p2.1],
        };
        wedge.push(wedge[0]);
        wedge.push(wedge[1]);
        out.loops.push(wedge);
    }
    Some(out)
}

/// `vpLtScale(doc, vp)` (PSLTSCALE): how much longer the model's dashes are cut for a viewport: 1 / its scale to six digits,
/// or 0 (the drawing has PSLTSCALE off, the viewport has no scale, the scale is 1, or nothing in the model draws a pattern).
pub fn vp_lt_scale(doc: &Doc, vp: &Entity) -> f64 {
    if doc.meta.get("psltscale").and_then(Value::as_f64) != Some(1.0) {
        return 0.0;
    }
    let s = js::to_number_opt(vp.get("s"));
    if !(s > 0.0) {
        return 0.0;
    }
    let lts = js::str_to_number(&js::to_exponential(1.0 / s, 5));
    if (lts - 1.0).abs() < 1e-5 {
        return 0.0;
    }
    let lov = match vp.get("lov") {
        Some(Value::Object(o)) => o.values().any(|v| {
            v.as_object().is_some_and(|ov| js::truthy(ov.get("lt")) && pattern_of(doc, ov.get("lt").and_then(Value::as_str)).is_some())
        }),
        _ => false,
    };
    if !lov {
        let pat = |n: Option<&str>| pattern_of(doc, n).is_some();
        let layers: std::collections::HashMap<&str, bool> =
            doc.layers.values().map(|l| (l.name.as_str(), pat(l.linetype.as_deref()))).collect();
        let uses = |e: &Entity| match &e.lt {
            None | Some(None) => e.layer.as_deref().and_then(|l| layers.get(l)).copied() == Some(true),
            Some(Some(n)) => pat(Some(n)),
        };
        let mut any = doc.model().any(&uses);
        if !any {
            any = doc.blocks.values().any(|b| b.entities.iter().any(&uses));
        }
        if !any {
            return 0.0;
        }
    }
    lts
}

/// `byLayerRuns(doc, e, parentLayer)`: in a formatted text, `\C256;` is the layer's colour whatever the text's own is: the
/// code is swapped for the layer's colour before the text goes out. Returns the new `mt`, or None when there is nothing to swap.
pub fn by_layer_runs(doc: &Doc, e: &Entity, parent_layer: Option<&str>) -> Option<String> {
    let mt = e.get("mt").and_then(Value::as_str)?;
    if !mt.contains("\\C256;") {
        return None;
    }
    let name = match e.layer.as_deref() {
        Some("0") if parent_layer.is_some_and(|p| !p.is_empty()) => parent_layer,
        l => l,
    };
    let color = name.and_then(|n| doc.layers.get(n)).map(|l| l.color.clone());
    let code = layer_color_code(color.as_ref());
    Some(mt.replace("\\C256;", &code))
}

fn layer_color_code(c: Option<&cc_cad::entity::Color>) -> String {
    use cc_cad::entity::Color;
    match c {
        Some(Color::Str(s)) if s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) => {
            let hex = u32::from_str_radix(&s[1..], 16).unwrap_or(0);
            format!("\\c{};", ((hex & 255) << 16) | (hex & 0xff00) | (hex >> 16))
        }
        Some(Color::Num(v)) => format!("\\C{};", if v.fract() == 0.0 && *v > 0.0 && *v < 256.0 { *v as i64 } else { 7 }),
        _ => "\\C7;".to_string(),
    }
}

/// `tooSmall(doc, blk, m, cull)`: does the block, placed by matrix m, fit in a square of side `cull`? (no box: no, it is drawn)
pub fn too_small(doc: &Doc, blk: &Block, m: &M, cull: f64) -> bool {
    let Some(bb) = block_box(blk, &doc.blocks, 0) else { return false };
    let b = bb.all;
    if !valid_bounds(&b) || b.min_x > b.max_x {
        return false;
    }
    let _ = empty_bounds;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in [(b.min_x, b.min_y), (b.max_x, b.min_y), (b.max_x, b.max_y), (b.min_x, b.max_y)] {
        let q = m_apply(m, cc_geom::P2::new(x, y));
        if q.x < x0 {
            x0 = q.x;
        }
        if q.x > x1 {
            x1 = q.x;
        }
        if q.y < y0 {
            y0 = q.y;
        }
        if q.y > y1 {
            y1 = q.y;
        }
    }
    x1 - x0 < cull && y1 - y0 < cull
}

/// What `out.pdf` gets: where the page's points land in the drawing, its clip and its settings.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfOut {
    pub file: Value,
    pub page: Value,
    pub m: [f64; 6],
    pub w: Value,
    pub h: Value,
    pub clip: Vec<f64>,
    pub clipped: bool,
    pub mono: bool,
    pub contrast: f64,
    pub layers: Value,
    pub alpha: f64,
}

/// `pdfOut(e, mm, o)`: an underlay's frame → what `out.pdf` gets. `alpha` is the walk's opacity (1 when none).
pub fn pdf_out(e: &Entity, mm: Option<&M>, alpha: Option<f64>) -> Option<PdfOut> {
    let p = e.get("pdf")?.as_object()?;
    let m = mm.copied().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let mut clip = Vec::new();
    if let Geo::Poly(pl) = &e.geo {
        for q in &pl.pts {
            let r = match mm {
                Some(m) => m_apply(m, q.p()),
                None => q.p(),
            };
            clip.push(r.x);
            clip.push(r.y);
        }
    }
    let fade = js::finite(p.get("fade")).map_or(0.0, |f| js::max(0.0, js::min(80.0, f)) / 100.0);
    Some(PdfOut {
        file: p.get("file").cloned().unwrap_or(Value::Null),
        page: p.get("page").cloned().unwrap_or(Value::Null),
        m,
        w: p.get("w").cloned().unwrap_or(Value::Null),
        h: p.get("h").cloned().unwrap_or(Value::Null),
        clip,
        clipped: js::truthy(p.get("clipped")),
        mono: js::truthy(p.get("mono")),
        contrast: js::finite(p.get("contrast")).unwrap_or(50.0),
        layers: match p.get("layers") {
            // JS: `typeof p.layers === 'object'`, so an array passes too (null does not)
            Some(v @ (Value::Object(_) | Value::Array(_))) => v.clone(),
            _ => serde_json::json!({}),
        },
        alpha: alpha.unwrap_or(1.0) * (1.0 - fade),
    })
}
