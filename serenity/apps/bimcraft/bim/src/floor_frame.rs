//! floor-frame.js (BimCraft 0.17.0): how a floor is built: a concrete slab, or framed with joists (0.12 DOME.30), or beam and block
//! (0.13 MW.108, `beam_block.rs`). Millimetres, plan in the storey's own axes.
//!
//! The property set `CadCraft_FloorFrame` on the slab holds the construction and its figures, the quantity set
//! `CadCraft_FloorFrameQuantities` the counted ones (see the JavaScript's header). Nothing here checks span or strength.

use crate::api::R;
use crate::beam_block::{self, BB_PSET_KEYS, Bb, BbLayout, bb_defaults, bb_layout_of, bb_thickness, clean_bb};
use crate::draw::writer::{QRow, W, round_d, round6, row};
use crate::jsv;
use crate::poly_clip::Pt;
use crate::wapi::P;
use cc_io_ifc::model::Id;
use serde_json::Value as J;

const IN: f64 = 25.4;
pub const FRAME_PSET: &str = "CadCraft_FloorFrame";
pub const FRAME_QTO: &str = "CadCraft_FloorFrameQuantities";
const MIN_SPACING: f64 = 100.0;
const MAX_JOISTS: usize = 600;

/// `FRAME_DEFAULTS(metric)`: spacing, width, sheathing, depth
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameDefaults {
    pub spacing: f64,
    pub width: f64,
    pub sheathing: f64,
    pub depth: f64,
}
pub fn frame_defaults(metric: bool) -> FrameDefaults {
    if metric {
        FrameDefaults { spacing: 400.0, width: 38.0, sheathing: 18.0, depth: 235.0 }
    } else {
        FrameDefaults { spacing: 16.0 * IN, width: 1.5 * IN, sheathing: 0.75 * IN, depth: 9.25 * IN }
    }
}
/// `CONSTRUCTIONS`: [value, language key] in the order every list shows them
pub const CONSTRUCTIONS: [(&str, &str); 3] =
    [("slab", "floorframe.cons.slab"), ("framed", "floorframe.cons.framed"), ("beamblock", "floorframe.cons.beamblock")];

/// A framed floor's settings (`cleanFrame`'s result for construction 'framed').
#[derive(Clone, Debug, PartialEq)]
pub struct Framed {
    pub spacing: f64,
    pub direction: f64,
    pub sheathing: f64,
    pub width: f64,
    pub joists3d: bool,
}
/// What a floor's frame is.
#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    Framed(Framed),
    BeamBlock(Bb),
}
impl Frame {
    /// `frame.construction`
    pub fn construction(&self) -> &'static str {
        match self {
            Frame::Framed(_) => "framed",
            Frame::BeamBlock(_) => "beamblock",
        }
    }
    /// the frame as the JavaScript object `cleanFrame` returns
    pub fn to_json(&self) -> J {
        match self {
            Frame::BeamBlock(b) => beam_block::bb_json(b),
            Frame::Framed(f) => serde_json::json!({
                "construction": "framed", "spacing": jsv::jnum(f.spacing), "direction": jsv::jnum(f.direction),
                "sheathing": jsv::jnum(f.sheathing), "width": jsv::jnum(f.width), "joists3d": f.joists3d,
            }),
        }
    }
}
/// `constructionOf(frame)`: 'framed' | 'beamblock' | 'slab'
pub fn construction_of(frame: Option<&J>) -> &'static str {
    match frame.and_then(|f| f.get("construction")).and_then(J::as_str) {
        Some("framed") => "framed",
        Some("beamblock") => "beamblock",
        _ => "slab",
    }
}
/// What a floor starts with when a construction is chosen (`startFloor`'s result).
#[derive(Clone, Debug, PartialEq)]
pub struct StartFloor {
    pub kind: Option<&'static str>,
    pub thickness: Option<f64>,
    pub frame: Option<Frame>,
}
/// `startFloor(cons, metric, poly)`: a slab is `{ frame: null }`; `poly` turns the joists or beams across the shorter side.
pub fn start_floor(cons: &str, metric: bool, poly: Option<&[Pt]>) -> StartFloor {
    let direction = poly.map_or(0.0, short_side_direction);
    match cons {
        "framed" => {
            let d = frame_defaults(metric);
            StartFloor {
                kind: Some("wood"),
                thickness: Some(d.depth + d.sheathing),
                frame: Some(Frame::Framed(Framed {
                    spacing: d.spacing,
                    direction,
                    sheathing: d.sheathing,
                    width: d.width,
                    joists3d: false,
                })),
            }
        }
        "beamblock" => {
            let mut b = bb_defaults(metric);
            b.direction = direction;
            StartFloor { kind: Some("concrete"), thickness: Some(bb_thickness(&b)), frame: Some(Frame::BeamBlock(b)) }
        }
        _ => StartFloor { kind: None, thickness: None, frame: None },
    }
}
fn num_or(v: Option<&J>, d: f64) -> f64 {
    let n = jsv::num(v);
    if n.is_finite() && !matches!(v, None | Some(J::Null)) && v != Some(&J::String(String::new())) { n } else { d }
}
/// `cleanFrame(f)`: None = not framed
pub fn clean_frame(f: &J) -> Option<Frame> {
    if f.get("construction").and_then(J::as_str) == Some("beamblock") {
        return clean_bb(f).map(Frame::BeamBlock);
    }
    if f.get("construction").and_then(J::as_str) != Some("framed") {
        return None;
    }
    let d = frame_defaults(false);
    let spacing = num_or(f.get("spacing"), d.spacing);
    let sheathing = num_or(f.get("sheathing"), d.sheathing);
    let width = num_or(f.get("width"), d.width);
    Some(Frame::Framed(Framed {
        spacing: if spacing >= MIN_SPACING { spacing } else { d.spacing },
        direction: ((num_or(f.get("direction"), 0.0) % 180.0) + 180.0) % 180.0,
        sheathing: if sheathing > 0.0 { sheathing } else { d.sheathing },
        width: if width > 0.0 { width } else { d.width },
        joists3d: jsv::truthy(f.get("joists3d")),
    }))
}
/// `shortSideDirection(poly)`: degrees; the joists run across the shorter side of the outline's box
pub fn short_side_direction(poly: &[Pt]) -> f64 {
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in poly {
        x0 = crate::js::min(x0, p[0]);
        x1 = crate::js::max(x1, p[0]);
        y0 = crate::js::min(y0, p[1]);
        y1 = crate::js::max(y1, p[1]);
    }
    if x1 - x0 <= y1 - y0 { 0.0 } else { 90.0 }
}
/// `clipLine(o, c, s, rings)`: the pieces of the line through point `o` with direction (c, s) that lie inside `rings` (even-odd fill).
pub fn clip_line(o: Pt, c: f64, s: f64, rings: &[&[Pt]]) -> Vec<[f64; 2]> {
    let mut ts: Vec<f64> = Vec::new();
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let (ax, ay, bx, by) = (a[0] - o[0], a[1] - o[1], b[0] - o[0], b[1] - o[1]);
            let (da, db) = (-s * ax + c * ay, -s * bx + c * by);
            if (da > 0.0) == (db > 0.0) {
                continue;
            }
            let k = da / (da - db);
            ts.push(c * (ax + k * (bx - ax)) + s * (ay + k * (by - ay)));
        }
    }
    ts.sort_by(|p, q| crate::js::num_cmp(*p, *q));
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < ts.len() {
        if ts[i + 1] - ts[i] > 1.0 {
            out.push([ts[i], ts[i + 1]]);
        }
        i += 2;
    }
    out
}
/// the area of a ring (absolute)
pub fn ring_area(r: &[Pt]) -> f64 {
    let n = r.len();
    let mut m = 0.0;
    for (i, p) in r.iter().enumerate() {
        let q = r[(i + 1) % n];
        m += p[0] * q[1] - q[0] * p[1];
    }
    (m / 2.0).abs()
}
/// `layout`'s result
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub joists: Vec<(Pt, Pt)>,
    pub count: usize,
    pub length: f64,
    pub sheathing_area: f64,
    pub capped: bool,
}
/// `layout(poly, holes, f)`: joist centre lines at `spacing`, the first along the low edge and one more against the far edge; each cut at the outline and at holes.
pub fn layout(poly: &[Pt], holes: &[Vec<Pt>], f: &Framed) -> Layout {
    if poly.len() < 3 {
        return Layout::default();
    }
    let a = (f.direction * std::f64::consts::PI) / 180.0;
    let (c, s) = (a.cos(), a.sin());
    let mut rings: Vec<&[Pt]> = vec![poly];
    rings.extend(holes.iter().map(|h| h.as_slice()));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in poly {
        let u = -s * p[0] + c * p[1];
        lo = crate::js::min(lo, u);
        hi = crate::js::max(hi, u);
    }
    let half = f.width / 2.0;
    let (first, last) = (lo + half, hi - half);
    let mut offs: Vec<f64> = Vec::new();
    if last >= first {
        let mut u = first;
        while u <= last + 1e-6 {
            offs.push(u);
            u += f.spacing;
        }
        if let Some(&l) = offs.last()
            && last - l > 1.0
        {
            offs.push(last);
        }
    } else {
        offs.push((lo + hi) / 2.0);
    }
    let mut joists: Vec<(Pt, Pt)> = Vec::new();
    let mut capped = false;
    for u in offs {
        let o = [-s * u, c * u];
        for [t0, t1] in clip_line(o, c, s, &rings) {
            if joists.len() >= MAX_JOISTS {
                capped = true;
                break;
            }
            joists.push(([o[0] + c * t0, o[1] + s * t0], [o[0] + c * t1, o[1] + s * t1]));
        }
        if capped {
            break;
        }
    }
    let length = joists.iter().fold(0.0, |m, j| m + cc_io_ifc::jsmath::hypot2(j.1[0] - j.0[0], j.1[1] - j.0[1]));
    Layout {
        count: joists.len(),
        joists,
        length,
        sheathing_area: ring_area(poly) - holes.iter().fold(0.0, |m, h| m + ring_area(h)),
        capped,
    }
}
fn rect(a: Pt, b: Pt, w: f64) -> [Pt; 4] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let h = cc_io_ifc::jsmath::hypot2(dx, dy);
    let d = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    let (nx, ny) = ((-dy / d) * (w / 2.0), (dx / d) * (w / 2.0));
    [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]]
}
/// `bodyItems(w, poly, holes, { offset, thickness, frame })`: the sheathing on top and the joist zone (or the joists), or the beam and block body.
pub fn body_items(w: &mut W<'_>, poly: &[Pt], holes: &[Vec<Pt>], offset: f64, thickness: f64, frame: &Frame) -> R<Vec<Id>> {
    let f = match frame {
        Frame::BeamBlock(b) => return beam_block::body_items(w, poly, holes, offset, thickness, b),
        Frame::Framed(f) => f,
    };
    let sh = crate::js::min(f.sheathing, thickness * 0.9);
    let depth = thickness - sh;
    let p = w.profile_voids(poly, holes, None)?;
    let mut items = vec![w.extrude(p, offset - sh, sh)?];
    if !f.joists3d {
        let p = w.profile_voids(poly, holes, None)?;
        items.push(w.extrude(p, offset - thickness, depth)?);
        return Ok(items);
    }
    for j in &layout(poly, holes, f).joists {
        let p = w.profile(&rect(j.0, j.1, f.width), None)?;
        items.push(w.extrude(p, offset - thickness, depth)?);
    }
    Ok(items)
}
fn is_true(p: Option<&P>) -> bool {
    match p {
        Some(P::Bool(b)) => *b,
        None | Some(P::Undef | P::Null) => false,
        Some(x) => matches!(crate::js::lower(&x.string()).as_str(), "t" | ".t" | "t." | ".t." | "true"),
    }
}
fn num_p(v: Option<&P>, d: f64) -> f64 {
    match v {
        None | Some(P::Undef | P::Null) => d,
        Some(P::Str(s)) if s.is_empty() => d,
        Some(x) => {
            let n = x.number();
            if n.is_finite() { n } else { d }
        }
    }
}
fn pj(v: Option<&P>) -> J {
    match v {
        None | Some(P::Undef) => J::Null,
        Some(x) => jsv::jnum(x.number()),
    }
}
fn read_bb(w: &W<'_>, p: &std::collections::HashMap<String, P>) -> Option<Bb> {
    let um = w.unit_mm;
    let mut o = serde_json::Map::new();
    o.insert("construction".into(), J::from("beamblock"));
    o.insert("direction".into(), jsv::jnum(num_p(p.get("BeamDirection"), 0.0)));
    if p.contains_key("BeamStart") && !matches!(p.get("BeamStart"), Some(P::Undef)) {
        o.insert("start".into(), jsv::jnum(num_p(p.get("BeamStart"), f64::NAN) * um));
    }
    o.insert("maxSpan".into(), jsv::jnum(num_p(p.get("MaxSpan"), 0.0) * um));
    o.insert("beams3d".into(), J::Bool(is_true(p.get("Beams3D"))));
    o.insert("catalogue".into(), J::from(p.get("CatalogueRow").filter(|x| x.truthy()).map(|x| x.string()).unwrap_or_default()));
    for (k, n) in BB_NAMES {
        o.insert(k.into(), jsv::jnum(num_p(p.get(n), f64::NAN) * um));
    }
    for (k, n) in BB_DENS {
        o.insert(k.into(), jsv::jnum(num_p(p.get(n), f64::NAN)));
    }
    let _ = pj;
    clean_bb(&J::Object(o))
}
/// `readFrame(w, id)`: the frame from the slab's pset, or None
pub fn read_frame(w: &mut W<'_>, id: Id) -> R<Option<Frame>> {
    let Some(p) = w.read_pset(id, FRAME_PSET)? else { return Ok(None) };
    let con = p.get("Construction").and_then(|c| c.as_str()).map(|c| c.into_owned());
    if con.as_deref() == Some("beamblock") {
        return Ok(read_bb(w, &p).map(Frame::BeamBlock));
    }
    if con.as_deref() != Some("framed") {
        return Ok(None);
    }
    let mm = |k: &str| num_p(p.get(k), f64::NAN) * w.unit_mm;
    let o = serde_json::json!({
        "construction": "framed", "spacing": jsv::jnum(mm("JoistSpacing")), "direction": jsv::jnum(num_p(p.get("JoistDirection"), 0.0)),
        "sheathing": jsv::jnum(mm("SheathingThickness")), "width": jsv::jnum(mm("JoistWidth")), "joists3d": is_true(p.get("Joists3D")),
    });
    Ok(clean_frame(&o))
}
/// What `writeFrame` returns: the layout and the depth and sheathing it used.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    Joists { layout: Layout, depth: f64, sheathing: f64 },
    BeamBlock { layout: BbLayout, depth: f64, sheathing: f64 },
}
/// `writeFrame(w, id, poly, holes, { offset, thickness, frame })`: the pset and the quantities; with no frame the pset says concrete (or is left alone when there never was one).
pub fn write_frame(w: &mut W<'_>, id: Id, poly: &[Pt], holes: &[Vec<Pt>], thickness: f64, frame: Option<&Frame>) -> R<Option<Written>> {
    let f = match frame {
        None => {
            if w.read_pset(id, FRAME_PSET)?.is_some() {
                w.upsert_pset(id, FRAME_PSET, &[row("Construction", "IFCLABEL", P::s("concrete"))])?;
            }
            return Ok(None);
        }
        Some(Frame::BeamBlock(b)) => return write_bb(w, id, poly, holes, thickness, b).map(Some),
        Some(Frame::Framed(f)) => f,
    };
    let l = layout(poly, holes, f);
    let sh = crate::js::min(f.sheathing, thickness * 0.9);
    let depth = thickness - sh;
    let num = |x: f64| P::Num(x);
    let rows = vec![
        row("Construction", "IFCLABEL", P::s("framed")),
        row("JoistDepth", "IFCPOSITIVELENGTHMEASURE", num(round6(w.u(depth)))),
        row("JoistSpacing", "IFCPOSITIVELENGTHMEASURE", num(round6(w.u(f.spacing)))),
        row("JoistDirection", "IFCREAL", num(round_d(f.direction, 4))),
        row("SheathingThickness", "IFCPOSITIVELENGTHMEASURE", num(round6(w.u(sh)))),
        row("JoistWidth", "IFCPOSITIVELENGTHMEASURE", num(round6(w.u(f.width)))),
        row("Joists3D", "IFCBOOLEAN", P::Bool(f.joists3d)),
        row("JoistCount", "IFCCOUNTMEASURE", num(l.count as f64)),
        row("JoistLength", "IFCLENGTHMEASURE", num(round6(w.u(l.length)))),
    ];
    w.upsert_pset(id, FRAME_PSET, &rows)?;
    let q: Vec<QRow> = vec![
        ("JoistCount".into(), "count", l.count as f64),
        ("JoistLength".into(), "length", l.length),
        ("SheathingArea".into(), "area", l.sheathing_area),
        ("JoistVolume".into(), "volume", l.length * f.width * depth),
    ];
    w.upsert_qto(id, FRAME_QTO, &q)?;
    Ok(Some(Written::Joists { layout: l, depth, sheathing: sh }))
}

const BB_NAMES: [(&str, &str); 9] = [
    ("beamWidth", "BeamWidth"),
    ("beamDepth", "BeamDepth"),
    ("bearing", "Bearing"),
    ("blockLength", "BlockLength"),
    ("blockWidth", "BlockWidth"),
    ("blockDepth", "BlockDepth"),
    ("topping", "ToppingThickness"),
    ("minGap", "MinGap"),
    ("lengthStep", "LengthStep"),
];
const BB_DENS: [(&str, &str); 3] = [("beamDensity", "BeamDensity"), ("blockDensity", "BlockDensity"), ("toppingDensity", "ToppingDensity")];
/// `bbSettingRows(w, f)`: the settings rows of a beam-and-block floor (derived floors write these first; the layout's counted figures follow)
pub fn bb_setting_rows(w: &W<'_>, f: &Bb) -> Vec<(String, String, P)> {
    let mut rows = vec![row("Construction", "IFCLABEL", P::s("beamblock"))];
    for (k, n) in BB_NAMES {
        rows.push(row(n, "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(f.get(k))))));
    }
    for (k, n) in BB_DENS {
        rows.push(row(n, "IFCREAL", P::Num(f.get(k))));
    }
    rows.push(row("BeamDirection", "IFCREAL", P::Num(round_d(f.direction, 4))));
    rows.push(row("BeamStart", "IFCLENGTHMEASURE", P::Num(round6(w.u(f.start)))));
    rows.push(row("Beams3D", "IFCBOOLEAN", P::Bool(f.beams3d)));
    rows.push(row("CatalogueRow", "IFCLABEL", P::s(&f.catalogue)));
    rows.push(row("MaxSpan", "IFCLENGTHMEASURE", P::Num(round6(w.u(f.max_span)))));
    let _ = BB_PSET_KEYS;
    rows
}
fn write_bb(w: &mut W<'_>, id: Id, poly: &[Pt], holes: &[Vec<Pt>], thickness: f64, f: &Bb) -> R<Written> {
    let l = bb_layout_of(poly, holes, f);
    let mut rows = bb_setting_rows(w, f);
    rows.push(row("BeamCount", "IFCCOUNTMEASURE", P::Num(l.beam_count as f64)));
    rows.push(row("BeamLength", "IFCLENGTHMEASURE", P::Num(round6(w.u(l.beam_length)))));
    rows.push(row("BlocksWhole", "IFCCOUNTMEASURE", P::Num(l.blocks_whole)));
    rows.push(row("BlocksCut", "IFCCOUNTMEASURE", P::Num(l.blocks_cut)));
    rows.push(row("ToppingVolume", "IFCVOLUMEMEASURE", P::Num(round6(l.topping_volume / 1e9))));
    w.upsert_pset(id, FRAME_PSET, &rows)?;
    let q: Vec<QRow> = vec![
        ("BeamCount".into(), "count", l.beam_count as f64),
        ("BeamLength".into(), "length", l.beam_length),
        ("BlocksWhole".into(), "count", l.blocks_whole),
        ("BlocksCut".into(), "count", l.blocks_cut),
        ("ToppingVolume".into(), "volume", l.topping_volume),
        ("BeamVolume".into(), "volume", l.beam_length * f.beam_width * f.beam_depth),
    ];
    w.upsert_qto(id, FRAME_QTO, &q)?;
    let sh = crate::js::min(f.topping, thickness * 0.9);
    Ok(Written::BeamBlock { layout: l, depth: thickness - sh, sheathing: sh })
}
