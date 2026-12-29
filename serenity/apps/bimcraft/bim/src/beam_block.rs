//! beam-block.js (BimCraft 0.17.0): a beam-and-block floor, laid out and counted (0.13 MW.108). Millimetres, plan in the storey's own
//! axes. Every starting figure is the JavaScript's ("not from a maker or a standard"). This counts and draws; it does not check span.
//!
//! `BB_DEFAULTS` → [`bb_defaults`], `cleanBB` → [`clean_bb`], `bbThickness` → [`bb_thickness`], `bbLayout` → [`bb_layout`],
//! `parseCatalogue` → [`parse_catalogue`], `bodyItems` → [`body_items`] (the solids it writes through the writer).

use crate::api::R;
use crate::draw::writer::W;
use crate::floor_frame::{clip_line, ring_area};
use crate::js::{max, str_num};
use crate::jsv;
use crate::poly_clip::Pt;
use cc_io_ifc::model::Id;
use serde_json::Value as J;

const IN: f64 = 25.4;
/// `BB_PSET_KEYS`
pub const BB_PSET_KEYS: [&str; 12] = [
    "beamWidth",
    "beamDepth",
    "bearing",
    "blockLength",
    "blockWidth",
    "blockDepth",
    "topping",
    "minGap",
    "lengthStep",
    "beamDensity",
    "blockDensity",
    "toppingDensity",
];
const MAX_BEAMS: usize = 600;
const EPS: f64 = 1e-6;

/// The settings of a beam-and-block floor (`cleanBB`'s result).
#[derive(Clone, Debug, PartialEq)]
pub struct Bb {
    pub beam_width: f64,
    pub beam_depth: f64,
    pub bearing: f64,
    pub block_length: f64,
    pub block_width: f64,
    pub block_depth: f64,
    pub topping: f64,
    pub min_gap: f64,
    pub length_step: f64,
    pub beam_density: f64,
    pub block_density: f64,
    pub topping_density: f64,
    pub direction: f64,
    pub start: f64,
    pub beams3d: bool,
    pub catalogue: String,
    pub max_span: f64,
}
impl Bb {
    /// the setting named by its `BB_PSET_KEYS` key
    pub fn get(&self, k: &str) -> f64 {
        match k {
            "beamWidth" => self.beam_width,
            "beamDepth" => self.beam_depth,
            "bearing" => self.bearing,
            "blockLength" => self.block_length,
            "blockWidth" => self.block_width,
            "blockDepth" => self.block_depth,
            "topping" => self.topping,
            "minGap" => self.min_gap,
            "lengthStep" => self.length_step,
            "beamDensity" => self.beam_density,
            "blockDensity" => self.block_density,
            _ => self.topping_density,
        }
    }
}
/// `BB_DEFAULTS(metric)` (the figures; direction, start etc. come from [`clean_bb`])
pub fn bb_defaults(metric: bool) -> Bb {
    let (beam_width, beam_depth, bearing, block_length, block_width, block_depth, topping, min_gap, length_step) = if metric {
        (125.0, 150.0, 100.0, 440.0, 215.0, 100.0, 50.0, 50.0, 50.0)
    } else {
        (5.0 * IN, 6.0 * IN, 4.0 * IN, 17.0 * IN, 8.0 * IN, 4.0 * IN, 2.0 * IN, 2.0 * IN, 2.0 * IN)
    };
    Bb {
        beam_width,
        beam_depth,
        bearing,
        block_length,
        block_width,
        block_depth,
        topping,
        min_gap,
        length_step,
        beam_density: 2400.0,
        block_density: 1400.0,
        topping_density: 2300.0,
        direction: 0.0,
        start: beam_width / 2.0,
        beams3d: false,
        catalogue: String::new(),
        max_span: 0.0,
    }
}
fn nonempty(v: Option<&J>) -> bool {
    !matches!(v, None | Some(J::Null)) && v != Some(&J::String(String::new()))
}
fn pos(v: Option<&J>, d: f64) -> f64 {
    let n = jsv::num(v);
    if nonempty(v) && n.is_finite() && n > 0.0 { n } else { d }
}
/// `cleanBB(f)`: the settings (every figure positive, else the starting one), or None when this is not a beam-and-block floor.
pub fn clean_bb(f: &J) -> Option<Bb> {
    if f.get("construction").and_then(J::as_str) != Some("beamblock") {
        return None;
    }
    let d = bb_defaults(true);
    let g = |k: &str| pos(f.get(k), d.get(k));
    let dir = jsv::num(f.get("direction"));
    let dir = if dir.is_nan() || dir == 0.0 { 0.0 } else { dir };
    let st = if nonempty(f.get("start")) { jsv::num(f.get("start")) } else { f64::NAN };
    let beam_width = g("beamWidth");
    Some(Bb {
        beam_width,
        beam_depth: g("beamDepth"),
        bearing: g("bearing"),
        block_length: g("blockLength"),
        block_width: g("blockWidth"),
        block_depth: g("blockDepth"),
        topping: g("topping"),
        min_gap: g("minGap"),
        length_step: g("lengthStep"),
        beam_density: g("beamDensity"),
        block_density: g("blockDensity"),
        topping_density: g("toppingDensity"),
        direction: ((dir % 180.0) + 180.0) % 180.0,
        start: if st.is_finite() && st >= 0.0 { st } else { beam_width / 2.0 },
        beams3d: jsv::truthy(f.get("beams3d")),
        catalogue: match f.get("catalogue") {
            Some(J::String(s)) => crate::js::slice16(s, 80),
            _ => String::new(),
        },
        max_span: pos(f.get("maxSpan"), 0.0),
    })
}
/// `bbThickness(f)`
pub fn bb_thickness(f: &Bb) -> f64 {
    f.topping + max(f.beam_depth, f.block_depth)
}
/// `cleanBB` of settings already clean (every number kept as it is)
pub fn bb_json(f: &Bb) -> J {
    let mut m = serde_json::Map::new();
    m.insert("construction".into(), J::from("beamblock"));
    for k in BB_PSET_KEYS {
        m.insert(k.into(), jsv::jnum(f.get(k)));
    }
    m.insert("direction".into(), jsv::jnum(f.direction));
    m.insert("start".into(), jsv::jnum(f.start));
    m.insert("beams3d".into(), J::Bool(f.beams3d));
    m.insert("catalogue".into(), J::from(f.catalogue.clone()));
    m.insert("maxSpan".into(), jsv::jnum(f.max_span));
    J::Object(m)
}
fn order_of(len: f64, f: &Bb) -> f64 {
    ((len + 2.0 * f.bearing) / f.length_step - EPS).ceil() * f.length_step
}

/// One beam of the layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Beam {
    pub a: Pt,
    pub b: Pt,
    pub length: f64,
    pub order_length: f64,
    pub index: usize,
}
/// One bay between two beams, or a strip at an edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Bay {
    pub poly: [Pt; 4],
    pub clear: f64,
    pub length: f64,
    pub kind: &'static str,
    pub beam: &'static str,
}
/// `bbLayout`'s result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BbLayout {
    pub beams: Vec<Beam>,
    pub bays: Vec<Bay>,
    pub beam_count: usize,
    /// [order length, count], shortest first
    pub beam_lengths: Vec<(f64, usize)>,
    pub beam_length: f64,
    pub blocks_whole: f64,
    pub blocks_cut: f64,
    pub topping_volume: f64,
    pub area: f64,
    pub weight_per_m2: f64,
    pub capped: bool,
    pub over_span: usize,
    pub error: &'static str,
}
/// `bbLayout(poly, holes, f)` (f as `cleanBB` takes it)
pub fn bb_layout(poly: &[Pt], holes: &[Vec<Pt>], frame: &J) -> BbLayout {
    match clean_bb(frame) {
        None => BbLayout { error: "construction", ..Default::default() },
        Some(f) => bb_layout_of(poly, holes, &f),
    }
}
/// [`bb_layout`] on settings already clean
pub fn bb_layout_of(poly: &[Pt], holes: &[Vec<Pt>], f: &Bb) -> BbLayout {
    if poly.len() < 3 {
        return BbLayout { error: "outline", ..Default::default() };
    }
    let area = ring_area(poly) - holes.iter().fold(0.0, |m, h| m + ring_area(h));
    if !(area > 1.0) {
        return BbLayout { error: "outline", ..Default::default() };
    }
    let a = (f.direction * std::f64::consts::PI) / 180.0;
    let (c, s) = (a.cos(), a.sin());
    let mut rings: Vec<&[Pt]> = vec![poly];
    rings.extend(holes.iter().map(|h| h.as_slice()));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in poly {
        let u = -s * p[0] + c * p[1];
        lo = lo.min(u);
        hi = hi.max(u);
    }
    let pitch = f.beam_width + f.block_length;
    let hw = f.beam_width / 2.0;
    let mut offs: Vec<f64> = Vec::new();
    let mut u = lo + f.start;
    while u + hw <= hi + EPS && offs.len() < MAX_BEAMS {
        offs.push(u);
        u += pitch;
    }
    let at = |u: f64| -> Pt { [-s * u, c * u] };
    let pt = |u: f64, t: f64| -> Pt {
        let o = at(u);
        [o[0] + c * t, o[1] + s * t]
    };
    let mut beams: Vec<Beam> = Vec::new();
    let mut runs: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut capped = false;
    for (i, &u) in offs.iter().enumerate() {
        runs.push(clip_line(at(u), c, s, &rings));
        for &[t0, t1] in &runs[i] {
            if beams.len() >= MAX_BEAMS {
                capped = true;
                break;
            }
            let length = t1 - t0;
            beams.push(Beam { a: pt(u, t0), b: pt(u, t1), length, order_length: order_of(length, f), index: i });
        }
    }
    let mut bays: Vec<Bay> = Vec::new();
    let (mut whole, mut cut, mut fill_vol) = (0.0, 0.0, 0.0);
    let blocks_in = |len: f64| -> (f64, f64) {
        let w = (len / f.block_width + EPS).floor();
        let rest = len - w * f.block_width;
        (w, if rest > 1.0 { 1.0 } else { 0.0 })
    };
    let bay = |bays: &mut Vec<Bay>, u0: f64, u1: f64, t0: f64, t1: f64, kind: &'static str, beam: &'static str| {
        bays.push(Bay { poly: [pt(u0, t0), pt(u0, t1), pt(u1, t1), pt(u1, t0)], clear: u1 - u0, length: t1 - t0, kind, beam });
    };
    for i in 0..offs.len().saturating_sub(1) {
        for &[a0, a1] in &runs[i] {
            for &[b0, b1] in &runs[i + 1] {
                let (t0, t1) = (a0.max(b0), a1.min(b1));
                if t1 - t0 <= 1.0 {
                    continue;
                }
                let (w, r) = blocks_in(t1 - t0);
                whole += w;
                cut += r;
                bay(&mut bays, offs[i] + hw, offs[i + 1] - hw, t0, t1, if r != 0.0 { "cut" } else { "block" }, "");
            }
        }
    }
    let mut strip = |bays: &mut Vec<Bay>, u0: f64, u1: f64, beam: &'static str| {
        let clear = u1 - u0;
        if !(clear > 1.0) {
            return;
        }
        for [t0, t1] in clip_line(at((u0 + u1) / 2.0), c, s, &rings) {
            if clear >= f.min_gap && clear < f.block_length {
                let (w, r) = blocks_in(t1 - t0);
                cut += w + r;
                bay(bays, u0, u1, t0, t1, "cut", beam);
            } else if clear < f.min_gap {
                fill_vol += clear * (t1 - t0) * f.block_depth;
                bay(bays, u0, u1, t0, t1, "fill", beam);
            } else {
                let (w, r) = blocks_in(t1 - t0);
                whole += w;
                cut += r;
                bay(bays, u0, u1, t0, t1, if r != 0.0 { "cut" } else { "block" }, beam);
            }
        }
    };
    if let (Some(&first), Some(&last)) = (offs.first(), offs.last()) {
        strip(&mut bays, lo, first - hw, "high");
        strip(&mut bays, last + hw, hi, "low");
    }
    let mut by: Vec<(f64, usize)> = Vec::new();
    for b in &beams {
        match by.iter_mut().find(|e| e.0 == b.order_length) {
            Some(e) => e.1 += 1,
            None => by.push((b.order_length, 1)),
        }
    }
    by.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
    let beam_length = beams.iter().fold(0.0, |m, b| m + b.length);
    let topping_volume = area * f.topping + fill_vol;
    let mm3 = beam_length * f.beam_width * f.beam_depth * f.beam_density
        + (whole + cut) * f.block_length * f.block_width * f.block_depth * f.block_density
        + topping_volume * f.topping_density;
    let over_span = if f.max_span != 0.0 { beams.iter().filter(|b| b.length > f.max_span).count() } else { 0 };
    BbLayout {
        beam_count: beams.len(),
        beams,
        bays,
        beam_lengths: by,
        beam_length,
        blocks_whole: whole,
        blocks_cut: cut,
        topping_volume,
        area,
        weight_per_m2: mm3 / 1e9 / (area / 1e6),
        capped,
        over_span,
        error: "",
    }
}

/// One row of a catalogue file.
#[derive(Clone, Debug, PartialEq)]
pub struct CatRow {
    pub name: String,
    pub beam_width: f64,
    pub beam_depth: f64,
    pub block_length: f64,
    pub block_width: f64,
    pub block_depth: f64,
    pub max_span: Option<f64>,
}
/// One refused line of a catalogue file (`why`: empty | header | many | row).
#[derive(Clone, Debug, PartialEq)]
pub struct CatError {
    pub line: usize,
    pub why: &'static str,
    pub names: Vec<String>,
    pub name: Option<String>,
}
fn cat_split(l: &str) -> Vec<String> {
    let sep = if l.contains(';') { ';' } else { ',' };
    l.split(sep)
        .map(|x| {
            let t = crate::js::trim(x);
            let t = t.strip_prefix('"').unwrap_or(t);
            t.strip_suffix('"').unwrap_or(t).to_string()
        })
        .collect()
}
/// `parseCatalogue(text)`: a header line with the names (any order, any case, ; or , between), then a row a line, millimetres.
pub fn parse_catalogue(text: &str) -> (Vec<CatRow>, Vec<CatError>) {
    let need = ["name", "beamwidth", "beamdepth", "blocklength", "blockwidth", "blockdepth"];
    let (mut rows, mut errors) = (Vec::new(), Vec::new());
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = t.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut head: Option<Vec<String>> = None;
    let mut hl = 0;
    for (i, l) in lines.iter().enumerate() {
        if !crate::js::trim(l).is_empty() {
            head = Some(
                cat_split(l)
                    .into_iter()
                    .map(|x| crate::js::lower(&x).chars().filter(|c| !(c.is_whitespace() || *c == '_' || *c == '-')).collect())
                    .collect(),
            );
            hl = i + 1;
            break;
        }
    }
    let Some(head) = head else {
        errors.push(CatError { line: 0, why: "empty", names: vec![], name: None });
        return (rows, errors);
    };
    let miss: Vec<String> = need.iter().filter(|k| !head.iter().any(|h| h == *k)).map(|k| (*k).to_string()).collect();
    if !miss.is_empty() {
        errors.push(CatError { line: hl, why: "header", names: miss, name: None });
        return (rows, errors);
    }
    let ix = |k: &str| head.iter().position(|h| h == k);
    for (i, l) in lines.iter().enumerate().skip(hl) {
        if crate::js::trim(l).is_empty() {
            continue;
        }
        if rows.len() >= 500 {
            errors.push(CatError { line: i + 1, why: "many", names: vec![], name: None });
            break;
        }
        let p = cat_split(l);
        let cell = |k: &str| ix(k).and_then(|j| p.get(j));
        let name = cell("name").cloned().unwrap_or_default();
        let num = |k: &str| -> f64 {
            match cell(k) {
                Some(v) if !v.is_empty() && cat_number(v) => str_num(&v.replace(',', ".")),
                _ => f64::NAN,
            }
        };
        let mut r = CatRow {
            name: name.clone(),
            beam_width: num("beamwidth"),
            beam_depth: num("beamdepth"),
            block_length: num("blocklength"),
            block_width: num("blockwidth"),
            block_depth: num("blockdepth"),
            max_span: None,
        };
        if ix("maxspan").is_some() && cell("maxspan").is_some_and(|v| !v.is_empty()) {
            r.max_span = Some(num("maxspan"));
        }
        let in5000 = |v: f64| v > 0.0 && v <= 5000.0;
        let bad = name.is_empty()
            || ![r.beam_width, r.beam_depth, r.block_length, r.block_width, r.block_depth].iter().all(|v| in5000(*v))
            || r.max_span.is_some_and(|m| !(m > 0.0 && m <= 50000.0));
        if bad {
            errors.push(CatError { line: i + 1, why: "row", names: vec![], name: Some(name) });
            continue;
        }
        rows.push(r);
    }
    (rows, errors)
}
/// `/^[+-]?\d+([.,]\d+)?$/`
fn cat_number(v: &str) -> bool {
    let s = v.strip_prefix(['+', '-']).unwrap_or(v);
    let (a, b) = match s.find(['.', ',']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit());
    digits(a) && b.is_none_or(digits)
}

fn rect_of(b: &Beam, w: f64) -> [Pt; 4] {
    let (dx, dy) = (b.b[0] - b.a[0], b.b[1] - b.a[1]);
    let h = cc_io_ifc::jsmath::hypot2(dx, dy);
    let d = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    let (nx, ny) = ((-dy / d) * (w / 2.0), (dx / d) * (w / 2.0));
    [[b.a[0] + nx, b.a[1] + ny], [b.b[0] + nx, b.b[1] + ny], [b.b[0] - nx, b.b[1] - ny], [b.a[0] - nx, b.a[1] - ny]]
}
/// `bodyItems(w, poly, holes, { offset, thickness, frame })`: the topping on top, the zone below (one block, or every beam its own solid).
pub fn body_items(w: &mut W<'_>, poly: &[Pt], holes: &[Vec<Pt>], offset: f64, thickness: f64, f: &Bb) -> R<Vec<Id>> {
    let tp = f.topping.min(thickness * 0.9);
    let depth = thickness - tp;
    let mut items = Vec::new();
    let p = w.profile_voids(poly, holes, None)?;
    items.push(w.extrude(p, offset - tp, tp)?);
    if !f.beams3d {
        let p = w.profile_voids(poly, holes, None)?;
        items.push(w.extrude(p, offset - thickness, depth)?);
        return Ok(items);
    }
    for b in &bb_layout_of(poly, holes, f).beams {
        let p = w.profile(&rect_of(b, f.beam_width), None)?;
        items.push(w.extrude(p, offset - thickness, depth)?);
    }
    Ok(items)
}
