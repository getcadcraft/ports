//! opening-kinds.js: the settings and shapes of the kinds that need more than boxes (0.14 MW.221): pivot, revolving and louvred
//! doors, louvred and tilt and turn windows, sectional garage doors, and glazing bars on any pane. Pure. Millimetres; the opening's
//! axes: x along the wall from its near edge, y across the wall (0 = its middle), z up from the sill.
//!
//! A solid is a box `[x0, y0, z0, x1, y1, z1]`, a polygon extruded from z0 to z1, or a section `[y, z]` swept from x0 to x1.

use serde_json::{Map, Value as J};

use crate::draw::m;
use crate::family_starters::StarterOpening;

const IN: f64 = 25.4;
const FRAME: f64 = 1.5 * IN;
const LEAF: f64 = 1.75 * IN;
const GLASS: f64 = 6.0;
const WFRAME: f64 = 2.0 * IN;
const WDEPTH: f64 = 4.5 * IN;

pub const BAR_MAX: f64 = 8.0;
pub const BAR_WIDTH: f64 = 22.0;
pub const PIVOT_OFFSET: f64 = 150.0;
pub const WINGS: f64 = 4.0;
pub const BLADE_PITCH: f64 = 100.0;
pub const BLADE_MAX: f64 = 60.0;
pub const PANELS: f64 = 4.0;
pub const PANEL_MAX: f64 = 8.0;
pub const TRACK_BEYOND: f64 = 300.0;
/// Start widths of a garage door, [metric, imperial].
pub const GARAGE_SINGLE: [f64; 2] = [2400.0, 8.0 * 12.0 * IN];
pub const GARAGE_DOUBLE: [f64; 2] = [4800.0, 16.0 * 12.0 * IN];

/// `Number(v)` of a JSON value as JavaScript coerces it (an object is NaN).
pub fn js_number(v: &J) -> f64 {
    match v {
        J::Null => 0.0,
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::String(s) => crate::js::str_num(s),
        J::Array(a) if a.is_empty() => 0.0,
        J::Array(a) if a.len() == 1 => a.first().map_or(f64::NAN, js_number),
        _ => f64::NAN,
    }
}

/// The settings a kind keeps (`cleanDetail`); a field not there is `None`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Detail {
    pub bars_across: Option<f64>,
    pub bars_up: Option<f64>,
    pub bar_width: Option<f64>,
    pub pivot: Option<f64>,
    pub wings: Option<f64>,
    pub blades: Option<f64>,
    pub pitch: Option<f64>,
    pub fill: Option<String>,
    pub panels: Option<f64>,
    pub track: Option<f64>,
}

impl Detail {
    /// The JSON the JavaScript object is (only the keys that are set).
    pub fn to_json(&self) -> J {
        let mut o = Map::new();
        let mut n = |k: &str, v: Option<f64>| {
            if let Some(v) = v {
                o.insert(k.into(), crate::jsv::jnum(v));
            }
        };
        n("barsAcross", self.bars_across);
        n("barsUp", self.bars_up);
        n("barWidth", self.bar_width);
        n("pivot", self.pivot);
        n("wings", self.wings);
        n("blades", self.blades);
        n("pitch", self.pitch);
        if let Some(f) = &self.fill {
            o.insert("fill".into(), J::String(f.clone()));
        }
        let mut n = |k: &str, v: Option<f64>| {
            if let Some(v) = v {
                o.insert(k.into(), crate::jsv::jnum(v));
            }
        };
        n("panels", self.panels);
        n("track", self.track);
        J::Object(o)
    }
    /// A detail read from an object (the keys of `to_json`).
    pub fn from_json(v: &J) -> Detail {
        let g = |k: &str| v.get(k).and_then(J::as_f64);
        Detail {
            bars_across: g("barsAcross"),
            bars_up: g("barsUp"),
            bar_width: g("barWidth"),
            pivot: g("pivot"),
            wings: g("wings"),
            blades: g("blades"),
            pitch: g("pitch"),
            fill: v.get("fill").and_then(J::as_str).map(str::to_string),
            panels: g("panels"),
            track: g("track"),
        }
    }
    fn is_empty(&self) -> bool {
        *self == Detail::default()
    }
}

/// `hasGlass(type)`: glazing bars can go on it.
pub fn has_glass(t: Option<&StarterOpening>) -> bool {
    match t {
        None => false,
        Some(t) => {
            if t.door {
                t.glazed || t.slide || t.sidelites != 0.0
            } else {
                !t.louvred
            }
        }
    }
}

fn int(v: Option<&J>, lo: f64, hi: f64, dflt: f64) -> f64 {
    match v {
        Some(v) if !v.is_null() && v.as_str() != Some("") && js_number(v).is_finite() => m::max(lo, m::min(hi, m::round(js_number(v)))),
        _ => dflt,
    }
}
fn len(v: Option<&J>, lo: f64, hi: f64, dflt: f64) -> f64 {
    match v {
        Some(v) if js_number(v).is_finite() && js_number(v) > 0.0 => m::max(lo, m::min(hi, js_number(v))),
        _ => dflt,
    }
}

/// `cleanDetail(type, raw, fresh)`: the settings this kind keeps, held to their ranges, or None (nothing to keep).
pub fn clean_detail(t: Option<&StarterOpening>, raw: Option<&J>, fresh: bool) -> Option<Detail> {
    let t = t?;
    let r = raw.filter(|v| !v.is_null() && v.as_bool() != Some(false) && v.as_str() != Some("") && v.as_f64() != Some(0.0));
    let g = |k: &str| r.and_then(|o| o.get(k));
    let mut out = Detail::default();
    if has_glass(Some(t)) {
        let across = int(g("barsAcross"), 0.0, BAR_MAX, 0.0);
        let up = int(g("barsUp"), 0.0, BAR_MAX, 0.0);
        if across != 0.0 || up != 0.0 {
            out.bars_across = Some(across);
            out.bars_up = Some(up);
            out.bar_width = Some(len(g("barWidth"), 5.0, 120.0, BAR_WIDTH));
        }
    }
    if t.pivot {
        out.pivot = Some(len(g("pivot"), 20.0, 2000.0, PIVOT_OFFSET));
    }
    if t.revolving {
        out.wings = Some(if g("wings").map(js_number) == Some(3.0) { 3.0 } else { WINGS });
    }
    if t.louvred {
        out.blades = Some(int(g("blades"), 0.0, BLADE_MAX, 0.0));
        out.pitch = Some(len(g("pitch"), 30.0, 600.0, BLADE_PITCH));
        out.fill = Some(if !t.door && g("fill").and_then(J::as_str) != Some("solid") { "glass".into() } else { "solid".into() });
    }
    if t.garage && (fresh || g("panels").is_some() || g("track").is_some()) {
        let track = g("track").map(js_number).unwrap_or(f64::NAN);
        out.panels = Some(int(g("panels"), 1.0, PANEL_MAX, PANELS));
        out.track = Some(if g("track").is_some() && track.is_finite() && track >= 0.0 { m::min(track, 5000.0) } else { TRACK_BEYOND });
    }
    if out.is_empty() { None } else { Some(out) }
}

/// `pivotAt(W, detail)`: where a pivot door turns: this far in from the hinge-side jamb of the leaf (never past 45 % of the leaf).
pub fn pivot_at(w: f64, detail: Option<&Detail>) -> f64 {
    let dp = detail.and_then(|d| d.pivot).map(J::from).unwrap_or(J::Null);
    let lenv = len(if dp.is_null() { None } else { Some(&dp) }, 20.0, 2000.0, PIVOT_OFFSET);
    m::min(lenv, (w - 2.0 * m::min(FRAME, w / 6.0)) * 0.45)
}

/// `blades(z0, z1, detail)` → (n, pitch)
pub fn blades(z0: f64, z1: f64, detail: Option<&Detail>) -> (f64, f64) {
    let clear = m::max(0.0, z1 - z0);
    let n = match detail.and_then(|d| d.blades) {
        Some(b) if b > 0.0 => b,
        _ => {
            let pj = detail.and_then(|d| d.pitch).map(J::from).unwrap_or(J::Null);
            let p = len(if pj.is_null() { None } else { Some(&pj) }, 30.0, 600.0, BLADE_PITCH);
            m::max(1.0, m::min(BLADE_MAX, m::round(clear / p)))
        }
    };
    (n, clear / n)
}

/// One solid of a kind's body.
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    Box { b: [f64; 6], style: &'static str },
    Poly { pts: Vec<[f64; 2]>, z0: f64, z1: f64, style: &'static str },
    Section { pts: Vec<[f64; 2]>, x0: f64, x1: f64, style: &'static str },
}
impl Solid {
    pub fn style(&self) -> &'static str {
        match self {
            Solid::Box { style, .. } | Solid::Poly { style, .. } | Solid::Section { style, .. } => style,
        }
    }
    /// The solid as the JavaScript object.
    pub fn to_json(&self) -> J {
        let pts = |p: &[[f64; 2]]| J::Array(p.iter().map(|q| J::Array(vec![crate::jsv::jnum(q[0]), crate::jsv::jnum(q[1])])).collect());
        match self {
            Solid::Box { b, style } => {
                serde_json::json!({"box": b.iter().map(|v| crate::jsv::jnum(*v)).collect::<Vec<_>>(), "style": style})
            }
            Solid::Poly { pts: p, z0, z1, style } => {
                serde_json::json!({"poly": pts(p), "z0": crate::jsv::jnum(*z0), "z1": crate::jsv::jnum(*z1), "style": style})
            }
            Solid::Section { pts: p, x0, x1, style } => {
                serde_json::json!({"section": pts(p), "x0": crate::jsv::jnum(*x0), "x1": crate::jsv::jnum(*x1), "style": style})
            }
        }
    }
}

/// What the kind functions read of an opening: its width, height, face (-1 right, 1 left), hand and kind.
#[derive(Clone, Debug, PartialEq)]
pub struct KindOp {
    pub door: bool,
    pub width: f64,
    pub height: f64,
    pub face_right: bool,
    pub hand_b: bool,
}

#[allow(clippy::too_many_arguments)]
fn louvre(
    out: &mut Vec<Solid>,
    x0: f64,
    x1: f64,
    z0: f64,
    z1: f64,
    mid: f64,
    depth: f64,
    s: f64,
    detail: Option<&Detail>,
    style: &'static str,
) {
    let (n, pitch) = blades(z0, z1, detail);
    let th = if style == "glass" { GLASS } else { 10.0 };
    let rise = m::min(pitch * 0.6, depth * 0.8);
    let half = depth / 2.0;
    let mut i = 0.0;
    while i < n {
        let zc = z0 + pitch * (i + 0.5);
        out.push(Solid::Section {
            pts: vec![
                [mid - s * half, zc + rise / 2.0 - th / 2.0],
                [mid + s * half, zc - rise / 2.0 - th / 2.0],
                [mid + s * half, zc - rise / 2.0 + th / 2.0],
                [mid - s * half, zc + rise / 2.0 + th / 2.0],
            ],
            x0,
            x1,
            style,
        });
        i += 1.0;
    }
}

/// `kindSolids(type, op, t, detail)`: the whole body of a kind boxes cannot say, or None (the family's own body stands).
pub fn kind_solids(ty: Option<&StarterOpening>, op: &KindOp, t: f64, detail: Option<&Detail>) -> Option<Vec<Solid>> {
    let ty = ty?;
    let (w, h) = (op.width, op.height);
    let s = if op.face_right { -1.0 } else { 1.0 };
    let mut out: Vec<Solid> = Vec::new();
    let f = m::min(FRAME, w / 6.0);
    let top = h - f;
    macro_rules! bx {
        ($x0:expr, $y0:expr, $z0:expr, $x1:expr, $y1:expr, $z1:expr, $st:expr) => {
            out.push(Solid::Box { b: [$x0, $y0, $z0, $x1, $y1, $z1], style: $st })
        };
    }
    macro_rules! jambs {
        () => {
            bx!(0.0, -t / 2.0, 0.0, f, t / 2.0, h, "frame");
            bx!(w - f, -t / 2.0, 0.0, w, t / 2.0, h, "frame");
            bx!(f, -t / 2.0, h - f, w - f, t / 2.0, h, "frame");
        };
    }
    if ty.door && ty.louvred {
        jambs!();
        let ly0 = if s > 0.0 { t / 2.0 - LEAF } else { -t / 2.0 };
        let ly1 = ly0 + LEAF;
        let stile = m::min(80.0, (w - 2.0 * f) / 4.0);
        let lo = m::min(180.0, h / 6.0);
        let hi = m::min(120.0, h / 8.0);
        bx!(f, ly0, 0.0, f + stile, ly1, top - 3.0, "leaf");
        bx!(w - f - stile, ly0, 0.0, w - f, ly1, top - 3.0, "leaf");
        bx!(f + stile, ly0, 0.0, w - f - stile, ly1, lo, "leaf");
        bx!(f + stile, ly0, top - 3.0 - hi, w - f - stile, ly1, top - 3.0, "leaf");
        louvre(&mut out, f + stile, w - f - stile, lo, top - 3.0 - hi, (ly0 + ly1) / 2.0, LEAF, s, detail, "leaf");
        return Some(out);
    }
    if !ty.door && ty.louvred {
        let wf = m::min(m::min(WFRAME, w / 6.0), h / 6.0);
        let d = m::min(WDEPTH, t);
        let y0 = if s > 0.0 { t / 2.0 - d } else { -t / 2.0 };
        let y1 = y0 + d;
        bx!(0.0, y0, 0.0, wf, y1, h, "frame");
        bx!(w - wf, y0, 0.0, w, y1, h, "frame");
        bx!(wf, y0, 0.0, w - wf, y1, wf, "frame");
        bx!(wf, y0, h - wf, w - wf, y1, h, "frame");
        let solid = detail.and_then(|d| d.fill.as_deref()) == Some("solid");
        louvre(&mut out, wf, w - wf, wf, h - wf, (y0 + y1) / 2.0, m::min(d * 0.8, 100.0), s, detail, if solid { "frame" } else { "glass" });
        return Some(out);
    }
    if ty.revolving {
        let r = w / 2.0;
        let cx = w / 2.0;
        let (wall, head) = (40.0, 120.0);
        let n = if detail.and_then(|d| d.wings) == Some(3.0) { 3.0 } else { WINGS };
        let at = |rr: f64, a: f64| -> [f64; 2] { [cx + rr * m::cos(a), rr * m::sin(a)] };
        for mid in [0.0, std::f64::consts::PI] {
            let steps = 8.0;
            let a0 = mid - std::f64::consts::PI / 4.0;
            let mut i = 0.0;
            while i < steps {
                let a = a0 + (std::f64::consts::PI / 2.0) * i / steps;
                let b = a0 + (std::f64::consts::PI / 2.0) * (i + 1.0) / steps;
                out.push(Solid::Poly {
                    pts: vec![at(r - wall, a), at(r, a), at(r, b), at(r - wall, b)],
                    z0: 0.0,
                    z1: h - head,
                    style: "glass",
                });
                i += 1.0;
            }
        }
        let mut k = 0.0;
        while k < n {
            let a = (if n == 3.0 { std::f64::consts::PI / 2.0 } else { std::f64::consts::PI / 4.0 }) + 2.0 * std::f64::consts::PI * k / n;
            let (c, si) = (m::cos(a), m::sin(a));
            let half = 20.0;
            let r1 = r - wall - 15.0;
            out.push(Solid::Poly {
                pts: vec![
                    [cx - si * -half, c * -half],
                    [cx + c * r1 - si * -half, si * r1 + c * -half],
                    [cx + c * r1 - si * half, si * r1 + c * half],
                    [cx - si * half, c * half],
                ],
                z0: 10.0,
                z1: h - head - 10.0,
                style: "glass",
            });
            k += 1.0;
        }
        let ring = |rr: f64, sides: usize| -> Vec<[f64; 2]> {
            (0..sides).map(|i| at(rr, 2.0 * std::f64::consts::PI * (i as f64) / (sides as f64))).collect()
        };
        out.push(Solid::Poly { pts: ring(40.0, 8), z0: 0.0, z1: h - head, style: "frame" });
        out.push(Solid::Poly { pts: ring(r, 32), z0: h - head, z1: h, style: "frame" });
        return Some(out);
    }
    if ty.garage && detail.and_then(|d| d.panels).is_some_and(|p| p != 0.0) {
        jambs!();
        let n = detail.and_then(|d| d.panels).unwrap_or(0.0);
        let gap = 12.0;
        let hh = top / n;
        let mut i = 0.0;
        while i < n {
            bx!(
                f,
                -LEAF / 2.0,
                hh * i + if i != 0.0 { gap / 2.0 } else { 0.0 },
                w - f,
                LEAF / 2.0,
                hh * (i + 1.0) - if i < n - 1.0 { gap / 2.0 } else { 0.0 },
                "garage"
            );
            if i < n - 1.0 {
                bx!(f, -LEAF / 6.0, hh * (i + 1.0) - gap / 2.0, w - f, LEAF / 6.0, hh * (i + 1.0) + gap / 2.0, "frame");
            }
            i += 1.0;
        }
        return Some(out);
    }
    None
}

/// `barSolids(parts, type, detail)`: glazing bars over every 'glass' box of `parts`.
pub fn bar_solids(parts: &[([f64; 6], &'static str)], ty: Option<&StarterOpening>, detail: Option<&Detail>) -> Vec<Solid> {
    let across = detail.and_then(|d| d.bars_across).unwrap_or(0.0);
    let up = detail.and_then(|d| d.bars_up).unwrap_or(0.0);
    if !has_glass(ty) || (across == 0.0 && up == 0.0) {
        return Vec::new();
    }
    let Some(ty) = ty else { return Vec::new() };
    let bw = detail.and_then(|d| d.bar_width).filter(|v| *v != 0.0).unwrap_or(BAR_WIDTH);
    let half = bw / 2.0;
    let mut out = Vec::new();
    for (b, st) in parts {
        if *st != "glass" {
            continue;
        }
        let [x0, y0, z0, x1, y1, z1] = *b;
        let xs: Vec<(f64, f64)> = if ty.stile { vec![(x0, (x0 + x1) / 2.0), ((x0 + x1) / 2.0, x1)] } else { vec![(x0, x1)] };
        let zs: Vec<(f64, f64)> = if ty.rail { vec![(z0, (z0 + z1) / 2.0), ((z0 + z1) / 2.0, z1)] } else { vec![(z0, z1)] };
        for (a, bb) in &xs {
            for (c, d) in &zs {
                let mut k = 1.0;
                while k <= across {
                    let z = c + (d - c) * k / (across + 1.0);
                    out.push(Solid::Box { b: [*a, y0 - 4.0, z - half, *bb, y1 + 4.0, z + half], style: "frame" });
                    k += 1.0;
                }
                let mut k = 1.0;
                while k <= up {
                    let x = a + (bb - a) * k / (up + 1.0);
                    out.push(Solid::Box { b: [x - half, y0 - 5.0, *c, x + half, y1 + 5.0, *d], style: "frame" });
                    k += 1.0;
                }
            }
        }
    }
    out
}

/// An arc of a kind symbol: either by two end points (`from`, `to`) or by two angles.
#[derive(Clone, Debug, PartialEq)]
pub struct KArc {
    pub c: [f64; 2],
    pub r: f64,
    pub from: Option<[f64; 2]>,
    pub to: Option<[f64; 2]>,
    pub a0: f64,
    pub a1: f64,
}
/// `kindSymbol`'s result.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct KindSymbol {
    pub lines: Vec<[f64; 4]>,
    pub thin: Vec<[f64; 4]>,
    pub dashed: Vec<[f64; 4]>,
    pub arcs: Vec<KArc>,
    pub reach: Option<[f64; 2]>,
}

/// `kindSymbol(type, op, t, detail)`: plan symbol pieces in (x along the wall, y), or None.
pub fn kind_symbol(ty: Option<&StarterOpening>, op: &KindOp, t: f64, detail: Option<&Detail>) -> Option<KindSymbol> {
    let ty = ty?;
    if !op.door {
        return None;
    }
    let w = op.width;
    let f = m::min(FRAME, w / 6.0);
    let s = if op.face_right { -1.0 } else { 1.0 };
    let face = s * t / 2.0;
    let mut out = KindSymbol::default();
    if ty.pivot {
        let off = pivot_at(w, detail);
        let long = w - 2.0 * f - off;
        let dir = if op.hand_b { -1.0 } else { 1.0 };
        let px = if op.hand_b { w - f - off } else { f + off };
        out.lines.push([px, -s * off, px, s * long]);
        out.arcs.push(KArc { c: [px, 0.0], r: long, from: Some([px, s * long]), to: Some([px + dir * long, 0.0]), a0: 0.0, a1: 0.0 });
        out.arcs.push(KArc { c: [px, 0.0], r: off, from: Some([px, -s * off]), to: Some([px - dir * off, 0.0]), a0: 0.0, a1: 0.0 });
        out.reach = Some([-off * s, long * s]);
        return Some(out);
    }
    if ty.revolving {
        let r = w / 2.0;
        let c = [w / 2.0, 0.0];
        let n = if detail.and_then(|d| d.wings) == Some(3.0) { 3.0 } else { WINGS };
        out.arcs.push(KArc { c, r, from: None, to: None, a0: 0.0, a1: std::f64::consts::PI });
        out.arcs.push(KArc { c, r, from: None, to: None, a0: std::f64::consts::PI, a1: 2.0 * std::f64::consts::PI });
        let mut k = 0.0;
        while k < n {
            let a = (if n == 3.0 { std::f64::consts::PI / 2.0 } else { std::f64::consts::PI / 4.0 }) + 2.0 * std::f64::consts::PI * k / n;
            out.lines.push([c[0], 0.0, c[0] + r * m::cos(a), r * m::sin(a)]);
            k += 1.0;
        }
        out.reach = Some([-r, r]);
        return Some(out);
    }
    if ty.garage {
        let run = op.height + detail.and_then(|d| d.track).unwrap_or(TRACK_BEYOND);
        out.dashed.push([f, face, f, face + s * run]);
        out.dashed.push([w - f, face, w - f, face + s * run]);
        out.thin.push([f, face, w - f, face]);
        return Some(out);
    }
    None
}

/// `tiltTurnMarks(op)`: the turn and tilt triangles of an elevation, `[x0, z0, x1, z1]` each.
pub fn tilt_turn_marks(width: f64, height: f64, hand_b: bool) -> Vec<[f64; 4]> {
    let (w, h) = (width, height);
    let wf = m::min(m::min(WFRAME, w / 6.0), h / 6.0);
    let hx = if hand_b { w - wf } else { wf };
    let far = if hand_b { wf } else { w - wf };
    vec![[far, wf, hx, h / 2.0], [far, h - wf, hx, h / 2.0], [wf, h - wf, w / 2.0, wf], [w - wf, h - wf, w / 2.0, wf]]
}
