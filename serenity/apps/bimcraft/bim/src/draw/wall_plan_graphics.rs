//! wall-plan-graphics.js (F04): the read-only plan graphics of walls: each wall's joined envelope cut by its openings, its layers as bands,
//! the open lines between them, the layer priority at junctions (WT.5), tapered walls (FX.1069), the sketch-stage look (BK.15), and the
//! outline of a group of touching walls. Pure: the model is read by the host and given as the plain rows below.
//!
//! The JavaScript's rows (`{ key, guid, poly, pieces, layers, boundaries, … }`) are [`Row`]s; `joinFill` (a joined element of the wall's
//! material, MW.1531) is set by the host before [`wall_plan_edges`]. A refusal is a [`JsErr`] with the JavaScript's message.

use std::collections::HashMap;

use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2};
use crate::draw::opening_heads::{Head, HoleOpening, at_cut};
use crate::draw::section_cut_priority::{segment_outside, subtract_convex};
use crate::draw::wall_model::{JoinWall, derive_joins};
use crate::draw::wall_outlines::{Geom, Outline, wall_geom};
use crate::draw::wall_taper::{TaperRow, faces_at, layers_at_ends, taper_faces, taper_of};
use crate::draw::walls_layerjoin::{JWall, clean_junction, layer_bands};
use crate::draw::walls_lod::lod_band;
use crate::hatch_patterns::{PatLine, pat_scale, pat_segments};

/// `PLAN_DETAILS`
pub const PLAN_DETAILS: [&str; 3] = ["coarse", "medium", "fine"];
/// `PLAN_CHORD_ERROR`: rendering chord error, not a model tolerance
pub const PLAN_CHORD_ERROR: f64 = 0.002;
/// `SKETCH_BAND`: the look of a sketch-stage wall (fill, colour, hatch colour, spacing)
pub const SKETCH_BAND: (&str, &str, &str, f64) = ("diagonal", "#ffffff", "#555555", 2.0);

// ------------------------------------------------------------------------------------------------------------------ rows in
/// A stored join of a wall (`wall.joins[]`): `{ key, kind, pos, other, otherPos, style, through }` (style and through as truthiness).
#[derive(Clone, Debug, PartialEq)]
pub struct WallJoin {
    pub key: String,
    pub kind: String,
    pub pos: String,
    pub other: String,
    pub other_pos: String,
    pub style: bool,
    pub through: bool,
}
/// A wall as the plan reads it.
#[derive(Clone, Debug, Default)]
pub struct PlanWall {
    pub id: f64,
    pub guid: String,
    pub a: V2,
    pub b: V2,
    pub t: f64,
    pub bulge: f64,
    pub ext_side: String,
    pub ts: Option<f64>,
    pub te: Option<f64>,
    pub fix: Option<String>,
    pub len: Option<f64>,
    pub join_off: (bool, bool),
    /// `wall.joins` (undefined = None; an empty list is still a list)
    pub joins: Option<Vec<WallJoin>>,
    /// `wall.assembly?.lod`
    pub lod: Option<f64>,
    /// `wall.assembly?.layers` (None: no recipe)
    pub layers: Option<Vec<J>>,
}
impl PlanWall {
    fn taper_row(&self) -> TaperRow {
        TaperRow {
            a: self.a,
            b: self.b,
            t: self.t,
            len: self.len,
            ts: self.ts,
            te: self.te,
            fix: self.fix.clone(),
            justification: None,
            ext_side: Some(self.ext_side.clone()),
        }
    }
}
/// An opening on a wall: `{ wall (the wall's id), offset, width, sill, height, head, kind, face, depth }`.
#[derive(Clone, Debug, Default)]
pub struct PlanOp {
    pub wall: f64,
    pub offset: f64,
    pub width: f64,
    pub sill: f64,
    pub height: f64,
    pub head: Option<Head>,
    pub kind: String,
    pub face: String,
    pub depth: f64,
}
/// A material: `{ id, name, color, fill, fillColor, patternLines }`.
#[derive(Clone, Debug, Default)]
pub struct Material {
    pub id: J,
    pub name: Option<String>,
    pub color: Option<String>,
    pub fill: Option<String>,
    pub fill_color: Option<String>,
    pub pattern_lines: Option<Vec<PatLine>>,
}
/// What `wallPlanGraphics` is asked: `{ detail, cutZ, scale, keyBase, priority, sketch }` (the JavaScript's defaults).
#[derive(Clone, Debug)]
pub struct Opts {
    pub detail: String,
    pub cut_z: f64,
    pub scale: f64,
    pub key_base: f64,
    pub priority: bool,
    pub sketch: bool,
}
impl Default for Opts {
    fn default() -> Opts {
        Opts { detail: "coarse".into(), cut_z: 1200.0, scale: 50.0, key_base: 0.0, priority: false, sketch: true }
    }
}

// ------------------------------------------------------------------------------------------------------------------ rows out
/// One layer of a drawn wall.
#[derive(Clone, Debug, Default)]
pub struct LayerOut {
    pub index: usize,
    pub material_id: J,
    pub kind: Option<String>,
    pub thickness: f64,
    pub thickness_start: Option<f64>,
    pub thickness_end: Option<f64>,
    pub from: f64,
    pub to: f64,
    pub polys: Vec<Vec<V2>>,
    pub fill: Option<String>,
    pub material_name: Option<String>,
    pub color: Option<String>,
    pub fill_color: Option<String>,
    pub pattern_lines: Option<Vec<PatLine>>,
    pub pattern_scale: Option<f64>,
    pub hatch: Vec<f64>,
    /// (what the junctions add, while they are being cleaned)
    pub added: Vec<Vec<V2>>,
}
/// An open line between layers (or the junction's own lines: `join`).
#[derive(Clone, Debug, Default)]
pub struct Boundary {
    pub offset: Option<f64>,
    pub slant: Option<[f64; 2]>,
    pub membrane: bool,
    pub color: Option<String>,
    pub join: bool,
    pub paths: Vec<Vec<V2>>,
}
/// A scene wall row.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub key: f64,
    pub guid: String,
    pub poly: Vec<V2>,
    pub pieces: Vec<Vec<V2>>,
    pub sketch: bool,
    pub layers: Option<Vec<LayerOut>>,
    pub boundaries: Option<Vec<Boundary>>,
    pub graphic_warning: Option<&'static str>,
    pub layer_joins: Option<usize>,
    /// MW.1531: a joined element of the wall's material, one outline with it
    pub join_fill: Option<Vec<Vec<V2>>>,
}

fn err(msg: &str) -> JsErr {
    JsErr(msg.to_string())
}
fn sc(scale: f64) -> f64 {
    if scale != 0.0 && !scale.is_nan() { scale } else { 50.0 }
}
fn lerp(a: V2, b: V2, k: f64) -> V2 {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

// ------------------------------------------------------------------------------------------------------------------ clipping
/// `clip(poly, axis, at, side)`: Sutherland–Hodgman against `p[axis] = at` (side 1 keeps `>=`, -1 keeps `<=`).
pub fn clip(poly: &[V2], axis: usize, at: f64, side: f64) -> Vec<V2> {
    let mut out = Vec::new();
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let ia = side * (a[axis] - at) >= -1e-9;
        let ib = side * (b[axis] - at) >= -1e-9;
        if ia {
            out.push(a);
        }
        if ia != ib {
            let t = (at - a[axis]) / (b[axis] - a[axis]);
            out.push([if axis == 0 { at } else { a[0] + (b[0] - a[0]) * t }, if axis == 1 { at } else { a[1] + (b[1] - a[1]) * t }]);
        }
    }
    out
}
/// `clipSlant(poly, y0, y1, L, side)` (FX.1069): clip by the line `y = y0 + (y1 - y0) x / L`; side 1 keeps what lies above it, -1 below.
pub fn clip_slant(poly: &[V2], y0: f64, y1: f64, l: f64, side: f64) -> Vec<V2> {
    let f = |x: f64| y0 + (y1 - y0) * x / l;
    let d = |q: V2| side * (q[1] - f(q[0]));
    let mut out = Vec::new();
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (da, db) = (d(a), d(b));
        let (ia, ib) = (da >= -1e-9, db >= -1e-9);
        if ia {
            out.push(a);
        }
        if ia != ib {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}
/// `slantSegments(poly, y0, y1, L)` (FX.1069): the stretch of the sloping line inside a polygon: shear it flat, find it, shear back.
pub fn slant_segments(poly: &[V2], y0: f64, y1: f64, l: f64) -> Vec<Vec<V2>> {
    let f = |x: f64| y0 + (y1 - y0) * x / l;
    let flat: Vec<V2> = poly.iter().map(|p| [p[0], p[1] - f(p[0])]).collect();
    boundary_segments(&flat, 0.0).into_iter().map(|seg| seg.into_iter().map(|p| [p[0], f(p[0])]).collect()).collect()
}
/// `inPoly(x, y, poly)` and `segDist` of model-plan.js
fn seg_dist(x: f64, y: f64, a: V2, b: V2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 != 0.0 && !l2.is_nan() { m::max(0.0, m::min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / l2)) } else { 0.0 };
    m::hypot(x - a[0] - t * dx, y - a[1] - t * dy)
}
/// `boundarySegments(poly, offset)`: where the line `y = offset` runs inside the polygon (a zero-width membrane on either outer face too).
pub fn boundary_segments(poly: &[V2], offset: f64) -> Vec<Vec<V2>> {
    let mut xs: Vec<f64> = Vec::new();
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] - offset).abs() < 1e-7 {
            xs.push(a[0]);
        }
        if (a[1] < offset && b[1] > offset) || (a[1] > offset && b[1] < offset) {
            xs.push(a[0] + (b[0] - a[0]) * (offset - a[1]) / (b[1] - a[1]));
        }
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for i in 0..xs.len().saturating_sub(1) {
        if xs[i + 1] - xs[i] < 1e-7 {
            continue;
        }
        let x = (xs[i] + xs[i + 1]) / 2.0;
        let on = (0..n).any(|j| seg_dist(x, offset, poly[j], poly[(j + 1) % n]) < 1e-7);
        if m::in_poly(x, offset, poly) || on {
            out.push(vec![[xs[i], offset], [xs[i + 1], offset]]);
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------------------------ the wall's own frame
/// `localEnvelope(poly, map)`: the envelope in (arc station, lateral offset). Bulged faces become horizontal lines; straight end caps are
/// sampled before mapping to keep existing caps.
pub fn local_envelope(poly: &Outline, g: &Geom) -> Vec<V2> {
    let to_l = |p: V2| {
        let q = g.param(p);
        [q.0, q.1]
    };
    let (true, Some(p)) = (matches!(g, Geom::Arc { .. }), poly.bulged.as_ref()) else {
        return poly.poly.iter().map(|p| to_l(*p)).collect();
    };
    let mut out = Vec::new();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        out.push(to_l([a[0], a[1]]));
        // `!a[2]`
        if (a[2] == 0.0 || a[2].is_nan()) && (to_l([a[0], a[1]])[0] - to_l([b[0], b[1]])[0]).abs() > 1e-6 {
            let n = (m::hypot(b[0] - a[0], b[1] - a[1]) / 2.0).ceil();
            let mut j = 1.0;
            while j < n {
                out.push(to_l([a[0] + (b[0] - a[0]) * j / n, a[1] + (b[1] - a[1]) * j / n]));
                j += 1.0;
            }
        }
    }
    out
}
/// `mappedPath(points, map, closed)`: back to the plan; on a curved wall, with chords within `PLAN_CHORD_ERROR`.
pub fn mapped_path(points: &[V2], g: &Geom, closed: bool) -> Vec<V2> {
    let Geom::Arc { k } = g else { return points.iter().map(|p| g.at(p[0], p[1])).collect() };
    let r = k.r;
    let mut out = Vec::new();
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        out.push(g.at(a[0], a[1]));
        if !closed && i == points.len() - 1 {
            break;
        }
        let radius = r + m::max(a[1].abs(), b[1].abs());
        let step = 2.0 * m::max(-1.0, 1.0 - PLAN_CHORD_ERROR / radius).acos();
        let n = m::max(1.0, ((b[0] - a[0]).abs() / r / step).ceil());
        let mut j = 1.0;
        while j < n {
            let q = lerp(a, b, j / n);
            out.push(g.at(q[0], q[1]));
            j += 1.0;
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------------------------ wallPieces (model-plan.js)
fn clip_y(p: &[V2], k: f64, side: f64) -> Vec<V2> {
    let inside = |q: V2| if side < 0.0 { q[1] <= k + 1e-9 } else { q[1] >= k - 1e-9 };
    let mut out = Vec::new();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (ia, ib) = (inside(a), inside(b));
        if ia {
            out.push(a);
        }
        if ia != ib {
            let t = (k - a[1]) / (b[1] - a[1]);
            out.push([a[0] + (b[0] - a[0]) * t, k]);
        }
    }
    out
}
fn clip_x(p: &[V2], k: f64, side: f64) -> Vec<V2> {
    let inside = |q: V2| if side < 0.0 { q[0] <= k + 1e-9 } else { q[0] >= k - 1e-9 };
    let mut out = Vec::new();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (ia, ib) = (inside(a), inside(b));
        if ia {
            out.push(a);
        }
        if ia != ib {
            let t = (k - a[0]) / (b[0] - a[0]);
            out.push([k, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}
/// An opening as the level cut finds it: `atCut` for a shaped head (MW.266), the opening itself otherwise.
fn cut_of(raw: &PlanOp, cut_z: f64) -> R<Option<PlanOp>> {
    if raw.head.is_none() {
        return Ok(Some(raw.clone()));
    }
    let h = HoleOpening { offset: raw.offset, width: raw.width, sill: raw.sill, height: raw.height, head: raw.head.clone() };
    Ok(at_cut(&h, cut_z)?.map(|o| PlanOp { offset: o.offset, width: o.width, sill: o.sill, height: o.height, head: o.head, ..raw.clone() }))
}
/// `wallPieces(wall, poly, openings, cutZ)` with a curved wall's polar frame, shaped heads and niches (model-plan.js).
pub fn wall_pieces(wall: &PlanWall, poly: &[V2], openings: &[&PlanOp], cut_z: f64) -> R<Vec<Vec<V2>>> {
    let ang = m::atan2(wall.b[1] - wall.a[1], wall.b[0] - wall.a[0]);
    let (c, s) = (m::cos(ang), m::sin(ang));
    let a = wall.a;
    let curved = wall.bulge != 0.0 && !wall.bulge.is_nan();
    let g = wall_geom(wall.a, wall.b, wall.bulge);
    let to_l = |p: V2| -> V2 {
        if curved {
            let q = g.param(p);
            [q.0, q.1]
        } else {
            [(p[0] - a[0]) * c + (p[1] - a[1]) * s, -(p[0] - a[0]) * s + (p[1] - a[1]) * c]
        }
    };
    let to_w = |q: V2| -> V2 { if curved { g.at(q[0], q[1]) } else { [a[0] + q[0] * c - q[1] * s, a[1] + q[0] * s + q[1] * c] } };
    let mut pieces: Vec<Vec<V2>> = vec![poly.iter().map(|p| to_l(*p)).collect()];
    for raw in openings {
        let Some(o) = cut_of(raw, cut_z)? else { continue };
        if !(o.width > 0.0) || cut_z < o.sill || cut_z > o.sill + o.height {
            continue; // both above the level's floor
        }
        if o.kind == "niche" {
            // MW.46: the outline steps in by the depth over the niche's width (a straight wall only)
            if curved {
                continue;
            }
            let mut next = Vec::new();
            for p in &pieces {
                let (l, r) = (clip_x(p, o.offset, -1.0), clip_x(p, o.offset + o.width, 1.0));
                let mut mid = clip_x(&clip_x(p, o.offset, 1.0), o.offset + o.width, -1.0);
                if mid.len() >= 3 {
                    let face = if o.face == "right" { m::min_of(mid.iter().map(|q| q[1])) } else { m::max_of(mid.iter().map(|q| q[1])) };
                    mid = clip_y(
                        &mid,
                        if o.face == "right" { face + o.depth } else { face - o.depth },
                        if o.face == "right" { 1.0 } else { -1.0 },
                    );
                }
                for q in [l, mid, r] {
                    if q.len() >= 3 {
                        next.push(q);
                    }
                }
            }
            pieces = next;
            continue;
        }
        let mut next = Vec::new();
        for p in &pieces {
            let (l, r) = (clip_x(p, o.offset, -1.0), clip_x(p, o.offset + o.width, 1.0));
            if l.len() >= 3 {
                next.push(l);
            }
            if r.len() >= 3 {
                next.push(r);
            }
        }
        pieces = next;
    }
    Ok(pieces.into_iter().map(|p| p.into_iter().map(to_w).collect()).collect())
}

// ------------------------------------------------------------------------------------------------------------------ the rows
/// A material id as a Map key (`Map` keys are compared as `SameValueZero`: a number is not its text).
fn id_key(v: Option<&J>) -> String {
    match v {
        None => "u".into(),
        Some(J::Null) => "z".into(),
        Some(J::Number(n)) => format!("n{}", crate::js::num_str(n.as_f64().unwrap_or(f64::NAN))),
        Some(J::String(s)) => format!("s{s}"),
        Some(o) => format!("o{o}"),
    }
}
fn layer_t(l: &J) -> Option<f64> {
    l.get("t").and_then(J::as_f64)
}
/// `layer.kind === 'cavity'`
fn cavity(l: &J) -> bool {
    l.get("kind").and_then(J::as_str) == Some("cavity")
}
/// `isSketchWall(wall)`: a type tagged LOD 100 or 200
pub fn is_sketch_wall(wall: &PlanWall) -> bool {
    lod_band(wall.lod) == "generic"
}
fn hatch_of(detail: &str, scale: f64, polys: &[Vec<V2>], fill: Option<&str>, own: Option<&[PatLine]>) -> Vec<f64> {
    if detail != "fine" || fill == Some("none") {
        return Vec::new();
    }
    if let Some(own) = own {
        return polys.iter().flat_map(|p| pat_segments(p, &[], own, pat_scale(own, sc(scale)))).collect();
    }
    match fill {
        Some(f @ ("diagonal" | "crosshatch")) => polys
            .iter()
            .flat_map(|p| crate::drafting::hatch_segments(p, &[], if f == "crosshatch" { "cross" } else { "diagonal" }, sc(scale) / 75.0))
            .collect(),
        _ => Vec::new(),
    }
}
/// `patternOf(fill, own)`: what a DWG / DXF hatch of this fill is scaled by (MW.707)
fn pattern_of(scale: f64, fill: Option<&str>, own: Option<&[PatLine]>) -> (Option<Vec<PatLine>>, Option<f64>) {
    if let Some(own) = own {
        return (Some(own.to_vec()), Some(pat_scale(own, sc(scale))));
    }
    if matches!(fill, Some("diagonal" | "crosshatch")) { (None, Some(sc(scale) / 75.0)) } else { (None, None) }
}
/// `n.toFixed(6)` (as a grouping key)
fn fixed6(x: f64) -> String {
    if x == 0.0 { "0.000000".into() } else { format!("{x:.6}") }
}
fn same_zero(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// `wallPlanGraphics(walls, outlines, openings, materials, opts)`: scene wall rows; invalid or unknown recipes keep the envelope only and
/// carry a diagnostic (`graphic_warning`). `outlines` is by the wall's GlobalId; `materials` None is the JavaScript's `undefined`.
pub fn wall_plan_graphics(
    walls: &[PlanWall],
    outlines: &HashMap<String, Outline>,
    openings: &[PlanOp],
    materials: Option<&[Material]>,
    o: &Opts,
) -> R<Vec<Row>> {
    if !PLAN_DETAILS.contains(&o.detail.as_str()) {
        return Err(err("Invalid plan detail"));
    }
    let detail = o.detail.as_str();
    let by_material: HashMap<String, &Material> = materials.unwrap_or(&[]).iter().map(|m| (id_key(Some(&m.id)), m)).collect();
    let empty = Outline { poly: Vec::new(), bulged: None, ends: None };
    let mut rows: Vec<Row> = Vec::new();
    for wall in walls {
        let outline = outlines.get(&wall.guid).unwrap_or(&empty);
        let poly = &outline.poly;
        let ops: Vec<&PlanOp> = openings.iter().filter(|x| x.wall == wall.id).collect();
        let mut row = Row {
            key: o.key_base + wall.id,
            guid: wall.guid.clone(),
            poly: poly.clone(),
            pieces: if poly.is_empty() { Vec::new() } else { wall_pieces(wall, poly, &ops, o.cut_z)? },
            ..Default::default()
        };
        let layers: Option<&Vec<J>> = wall.layers.as_ref();
        // 0.10 BK.15: a sketch-stage wall is one hatched band at every detail level: no layers, no layer lines, whatever its type holds.
        if o.sketch && !poly.is_empty() && is_sketch_wall(wall) {
            let polys: Vec<Vec<V2>> = row.pieces.iter().filter(|p| p.len() >= 3).cloned().collect();
            row.sketch = true;
            let hatch = polys
                .iter()
                .flat_map(|p| crate::drafting::hatch_segments(p, &[], "diagonal", SKETCH_BAND.3 * sc(o.scale) / 75.0))
                .collect();
            row.layers = Some(vec![LayerOut {
                index: 0,
                material_id: J::Null,
                kind: Some("material".into()),
                thickness: wall.t,
                from: wall.t / 2.0,
                to: -wall.t / 2.0,
                polys,
                fill: Some(SKETCH_BAND.0.into()),
                color: Some(SKETCH_BAND.1.into()),
                fill_color: Some(SKETCH_BAND.2.into()),
                hatch,
                ..Default::default()
            }]);
            row.boundaries = Some(Vec::new());
            rows.push(row);
            continue;
        }
        if detail == "coarse" || poly.is_empty() {
            rows.push(row);
            continue;
        }
        let trow = wall.taper_row();
        let tapered = taper_of(&trow).is_some() && !(wall.bulge != 0.0 && !wall.bulge.is_nan());
        let has_layers = layers.is_some_and(|l| !l.is_empty());
        let ends = if tapered && has_layers { layers.and_then(|l| layers_at_ends(l, wall.ts, wall.te)) } else { None };
        let unavailable = materials.is_none()
            || !has_layers
            || layers.is_some_and(|ls| {
                ls.iter().any(|l| {
                    !layer_t(l).is_some_and(|t| t.is_finite())
                        || layer_t(l).is_some_and(|t| t < 0.0)
                        || (!cavity(l) && !by_material.contains_key(&id_key(l.get("materialId"))))
                })
            })
            || if tapered {
                ends.is_none()
            } else {
                (layers.map_or(0.0, |ls| ls.iter().fold(0.0, |s, l| s + layer_t(l).unwrap_or(0.0))) - wall.t).abs() > 0.005
            };
        if unavailable {
            row.graphic_warning = Some("unavailable");
            rows.push(row);
            continue;
        }
        let none: Vec<J> = Vec::new();
        let layers: &[J] = layers.map_or(none.as_slice(), |v| v.as_slice());
        let g = wall_geom(wall.a, wall.b, wall.bulge);
        let local = local_envelope(outline, &g);
        let mut pieces: Vec<Vec<V2>> = vec![local.clone()];
        for raw in &ops {
            let Some(op) = cut_of(raw, o.cut_z)? else { continue }; // MW.266
            if !(op.width > 0.0) || o.cut_z < op.sill || o.cut_z > op.sill + op.height {
                continue;
            }
            if op.kind == "niche" {
                // MW.46: a recess in one face: the outline steps in by its depth over its width, the rest of the wall stays
                if wall.bulge != 0.0 && !wall.bulge.is_nan() {
                    continue;
                }
                let fm = faces_at(&trow, op.offset + op.width / 2.0, None);
                let face = if op.face == "right" { fm.1 } else { fm.0 }; // FX.1069: the faces where it stands
                let back = if op.face == "right" { face + op.depth } else { face - op.depth };
                let side = if op.face == "right" { 1.0 } else { -1.0 };
                pieces = pieces
                    .iter()
                    .flat_map(|p| {
                        vec![
                            clip(p, 0, op.offset, -1.0),
                            clip(&clip(&clip(p, 0, op.offset, 1.0), 0, op.offset + op.width, -1.0), 1, back, side),
                            clip(p, 0, op.offset + op.width, 1.0),
                        ]
                    })
                    .filter(|p| p.len() >= 3)
                    .collect();
                continue;
            }
            pieces = pieces
                .iter()
                .flat_map(|p| vec![clip(p, 0, op.offset, -1.0), clip(p, 0, op.offset + op.width, 1.0)])
                .filter(|p| p.len() >= 3)
                .collect();
        }
        // Refine the same analytic envelope for the visible outline, including in PDF.
        row.poly = mapped_path(&local, &g, true);
        row.pieces = pieces.iter().map(|p| mapped_path(p, &g, true)).collect();
        let mut out_layers: Vec<LayerOut> = Vec::new();
        let mut bounds: Vec<(String, Boundary)> = Vec::new();
        let sign = if wall.ext_side == "right" { -1.0 } else { 1.0 };
        let mat_of = |l: &J| by_material.get(&id_key(l.get("materialId"))).copied();
        let kind_of = |l: &J| l.get("kind").and_then(J::as_str).map(str::to_string);
        let mid_of = |l: &J| l.get("materialId").cloned().unwrap_or(J::Null);
        // `material.fillColor` of a layer with no material is a TypeError in the JavaScript
        let fill_color_of = |m: Option<&Material>| -> R<Option<String>> {
            m.map(|m| m.fill_color.clone()).ok_or_else(|| err("Cannot read properties of undefined (reading 'fillColor')"))
        };
        let fill_of = |l: &J, m: Option<&Material>| -> R<Option<String>> {
            if cavity(l) {
                Ok(Some("none".into()))
            } else {
                m.map(|m| m.fill.clone()).ok_or_else(|| err("Cannot read properties of undefined (reading 'fill')"))
            }
        };
        if tapered {
            // FX.1069: every layer line runs straight from its place at the start to its place at the end
            let Some(f) = taper_faces(&trow) else { return Err(err("taper")) };
            let big_l = g.l();
            let (mut o0, mut o1) = if sign > 0.0 { (f.yl0, f.yl1) } else { (f.yr0, f.yr1) };
            let Some((ea, eb)) = ends.as_ref() else { return Err(err("taper")) };
            for (index, layer) in layers.iter().enumerate() {
                let t = layer_t(layer).unwrap_or(0.0);
                let (ta, tb) = (layer_t(&ea[index]).unwrap_or(f64::NAN), layer_t(&eb[index]).unwrap_or(f64::NAN));
                let (e0, e1) = (o0 - sign * ta, o1 - sign * tb);
                let material = mat_of(layer);
                let (lo, hi) = if sign > 0.0 { ([e0, e1], [o0, o1]) } else { ([o0, o1], [e0, e1]) };
                let polys: Vec<Vec<V2>> = if t == 0.0 {
                    Vec::new()
                } else {
                    pieces
                        .iter()
                        .map(|p| clip_slant(&clip_slant(p, lo[0], lo[1], big_l, 1.0), hi[0], hi[1], big_l, -1.0))
                        .filter(|p| p.len() >= 3)
                        .map(|p| mapped_path(&p, &g, true))
                        .collect()
                };
                let fill = fill_of(layer, material)?;
                let own: Option<&[PatLine]> =
                    if fill.as_deref() == Some("none") { None } else { material.and_then(|m| m.pattern_lines.as_deref()) };
                let hatch = hatch_of(detail, o.scale, &polys, fill.as_deref(), own);
                let (pl, ps) = pattern_of(o.scale, fill.as_deref(), own);
                out_layers.push(LayerOut {
                    index,
                    material_id: mid_of(layer),
                    kind: kind_of(layer),
                    thickness: (ta + tb) / 2.0,
                    thickness_start: Some(ta),
                    thickness_end: Some(tb),
                    from: (o0 + o1) / 2.0,
                    to: (e0 + e1) / 2.0,
                    polys,
                    fill: fill.clone(),
                    material_name: material.and_then(|m| m.name.clone()),
                    color: material.and_then(|m| m.color.clone()),
                    fill_color: material.and_then(|m| m.fill_color.clone()),
                    pattern_lines: pl,
                    pattern_scale: ps,
                    hatch,
                    added: Vec::new(),
                });
                let k = format!("{}|{}", fixed6(o0), fixed6(o1));
                let at = bounds.iter().position(|(x, _)| *x == k);
                if index > 0 && t > 0.0 && at.is_none() {
                    bounds.push((k.clone(), Boundary { offset: Some((o0 + o1) / 2.0), slant: Some([o0, o1]), ..Default::default() }));
                }
                if t == 0.0 {
                    let b = Boundary {
                        offset: Some((o0 + o1) / 2.0),
                        slant: Some([o0, o1]),
                        membrane: true,
                        color: fill_color_of(material)?,
                        ..Default::default()
                    };
                    match bounds.iter().position(|(x, _)| *x == k) {
                        Some(i) => bounds[i].1 = b,
                        None => bounds.push((k, b)),
                    }
                }
                o0 = e0;
                o1 = e1;
            }
            let mut bs = Vec::new();
            for (_, b) in bounds {
                let slant = b.slant.unwrap_or([0.0, 0.0]);
                let mut paths = Vec::new();
                for p in &pieces {
                    for seg in slant_segments(p, slant[0], slant[1], big_l) {
                        paths.push(mapped_path(&seg, &g, false));
                    }
                }
                bs.push(Boundary { paths, ..b });
            }
            row.layers = Some(out_layers);
            row.boundaries = Some(bs);
            rows.push(row);
            continue;
        }
        let mut off = sign * wall.t / 2.0;
        let mut boundaries: Vec<Boundary> = Vec::new();
        for (index, layer) in layers.iter().enumerate() {
            let t = layer_t(layer).unwrap_or(0.0);
            let end = off - sign * t;
            let material = mat_of(layer);
            let polys: Vec<Vec<V2>> = if t == 0.0 {
                Vec::new()
            } else {
                pieces
                    .iter()
                    .map(|p| clip(&clip(p, 1, m::min(off, end), 1.0), 1, m::max(off, end), -1.0))
                    .filter(|p| p.len() >= 3)
                    .map(|p| mapped_path(&p, &g, true))
                    .collect()
            };
            let fill = fill_of(layer, material)?;
            let own: Option<&[PatLine]> =
                if fill.as_deref() == Some("none") { None } else { material.and_then(|m| m.pattern_lines.as_deref()) };
            let hatch = hatch_of(detail, o.scale, &polys, fill.as_deref(), own);
            let (pl, ps) = pattern_of(o.scale, fill.as_deref(), own);
            out_layers.push(LayerOut {
                index,
                material_id: mid_of(layer),
                kind: kind_of(layer),
                thickness: t,
                from: off,
                to: end,
                polys,
                fill,
                material_name: material.and_then(|m| m.name.clone()),
                color: material.and_then(|m| m.color.clone()),
                fill_color: material.and_then(|m| m.fill_color.clone()),
                pattern_lines: pl,
                pattern_scale: ps,
                hatch,
                ..Default::default()
            });
            let at = boundaries.iter().position(|b| b.offset.is_some_and(|x| same_zero(x, off)));
            if index > 0 && t > 0.0 && at.is_none() {
                boundaries.push(Boundary { offset: Some(off), ..Default::default() });
            }
            if t == 0.0 {
                let b = Boundary { offset: Some(off), membrane: true, color: fill_color_of(material)?, ..Default::default() };
                match boundaries.iter().position(|b| b.offset.is_some_and(|x| same_zero(x, off))) {
                    Some(i) => boundaries[i] = b,
                    None => boundaries.push(b),
                }
            }
            off = end;
        }
        let mut bs = Vec::new();
        for b in boundaries {
            let mut paths = Vec::new();
            for p in &pieces {
                for seg in boundary_segments(p, b.offset.unwrap_or(f64::NAN)) {
                    paths.push(mapped_path(&seg, &g, false));
                }
            }
            bs.push(Boundary { paths, ..b });
        }
        row.layers = Some(out_layers);
        row.boundaries = Some(bs);
        rows.push(row);
    }
    if o.priority && detail != "coarse" {
        clean_layer_joins(&mut rows, walls, outlines, detail, o.scale);
    }
    Ok(rows)
}
struct Rec {
    key: String,
    kind: String,
    a: (String, String),
    b: (String, String),
    through: Option<String>,
}
/// 0.9 WT.5: layer priority at junctions (walls/layerjoin.js): at an L, T or X of two straight walls whose layers are drawn, the stronger
/// layer cuts the weaker. Display only: the envelope, the join record and the model are not touched. Each row's layer polygons lose what
/// another wall's layer took and gain what its own layers took; its boundary lines are interrupted inside the cuts; the junction's own lines
/// come as one more entry of `boundaries` (`join`). Rows that take part say so (`layer_joins`).
fn clean_layer_joins(rows: &mut [Row], walls: &[PlanWall], outlines: &HashMap<String, Outline>, detail: &str, scale: f64) {
    let row_at: HashMap<String, usize> = rows.iter().enumerate().map(|(i, r)| (r.guid.clone(), i)).collect();
    let wall_at: HashMap<String, usize> = walls.iter().enumerate().map(|(i, w)| (w.guid.clone(), i)).collect();
    let can_of = |g: &str| -> bool {
        let (Some(wi), Some(ri)) = (wall_at.get(g), row_at.get(g)) else { return false };
        let (w, r) = (&walls[*wi], &rows[*ri]);
        r.layers.is_some()
            && !r.sketch
            && !(w.bulge != 0.0 && !w.bulge.is_nan())
            && taper_of(&w.taper_row()).is_none()
            && outlines.get(g).is_some_and(|p| p.ends.is_some())
            && w.layers.is_some() // a tapered wall's layer lines are not parallel to its axis: cleaned by its outline only (FX.1069)
    };
    let can_map: HashMap<String, bool> = walls.iter().map(|w| (w.guid.clone(), can_of(&w.guid))).collect();
    let can = |g: &str| can_map.get(g).copied().unwrap_or(false);
    // the joins: the file's records when the walls carry them (readWalls), else what the geometry says (a file with no records yet)
    let mut recs: Vec<Rec> = Vec::new();
    if walls.iter().any(|w| w.joins.is_some()) {
        for w in walls {
            for j in w.joins.iter().flatten() {
                if !recs.iter().any(|r| r.key == j.key) {
                    recs.push(Rec {
                        key: j.key.clone(),
                        kind: j.kind.clone(),
                        a: (w.guid.clone(), j.pos.clone()),
                        b: (j.other.clone(), j.other_pos.clone()),
                        through: if j.style { Some(if j.through { w.guid.clone() } else { j.other.clone() }) } else { None },
                    });
                }
            }
        }
    } else {
        let jw: Vec<JoinWall> = walls
            .iter()
            .map(|w| JoinWall { guid: w.guid.clone(), a: w.a, b: w.b, t: w.t, bulge: w.bulge, off_a: w.join_off.0, off_b: w.join_off.1 })
            .collect();
        for r in derive_joins(&jw, 1.0) {
            if !recs.iter().any(|x| x.key == r.key) {
                recs.push(Rec {
                    key: r.key,
                    kind: r.kind.to_string(),
                    a: (r.a.guid, r.a.pos.to_string()),
                    b: (r.b.guid, r.b.pos.to_string()),
                    through: None,
                });
            }
        }
    }
    // an end that takes part in more than one join is a node of three walls or more (or a corner on another wall's side): left alone
    let mut end_use: HashMap<String, usize> = HashMap::new();
    for r in &recs {
        for x in [&r.a, &r.b] {
            if x.1 != "mid" {
                *end_use.entry(format!("{}:{}", x.0, x.1)).or_insert(0) += 1;
            }
        }
    }
    let side = |x: &(String, String)| -> Option<JWall> {
        let w = &walls[*wall_at.get(&x.0)?];
        let end = if x.1 == "start" {
            Some('a')
        } else if x.1 == "end" {
            Some('b')
        } else {
            None
        };
        let poly = outlines.get(&x.0)?;
        let face = end.and_then(|e| poly.ends.map(|ends| ends[if e == 'a' { 0 } else { 1 }]));
        Some(JWall {
            key: w.guid.clone(),
            a: w.a,
            b: w.b,
            bands: layer_bands(w.layers.as_deref().unwrap_or(&[]), &w.ext_side),
            body: Some(poly.poly.clone()),
            end,
            face,
        })
    };
    let mut cuts: Vec<(String, Vec<Vec<V2>>)> = Vec::new();
    let mut touched: Vec<String> = Vec::new();
    for r in &recs {
        if !can(&r.a.0) || !can(&r.b.0) {
            continue;
        }
        if [&r.a, &r.b].iter().any(|x| x.1 != "mid" && end_use.get(&format!("{}:{}", x.0, x.1)) != Some(&1)) {
            continue;
        }
        let (Some(&ai), Some(&bi)) = (wall_at.get(&r.a.0), wall_at.get(&r.b.0)) else { continue };
        let (wa, wb) = (&walls[ai], &walls[bi]);
        // an X: the stored continuous wall, else the thicker, else the first
        let through = if r.kind != "X" {
            None
        } else {
            Some(
                r.through
                    .clone()
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| if wb.t > wa.t + 1e-6 { wb.guid.clone() } else { wa.guid.clone() }),
            )
        };
        let (Some(sa), Some(sb)) = (side(&r.a), side(&r.b)) else { continue };
        let j = clean_junction(&r.kind, &[sa, sb], through.as_deref());
        if j.adds.is_empty() && j.cuts.is_empty() && j.lines.is_empty() {
            continue;
        }
        for c in &j.cuts {
            match cuts.iter_mut().find(|(g, _)| *g == c.wall) {
                Some((_, v)) => v.push(c.poly.clone()),
                None => cuts.push((c.wall.clone(), vec![c.poly.clone()])),
            }
        }
        for g in [&r.a.0, &r.b.0] {
            if let Some(&ri) = row_at.get(g) {
                rows[ri].layer_joins = Some(rows[ri].layer_joins.unwrap_or(0) + 1);
            }
            if !touched.contains(g) {
                touched.push(g.clone());
            }
        }
        if let Some(&first) = row_at.get(&r.a.0) {
            if !j.lines.is_empty() {
                let bs = rows[first].boundaries.get_or_insert_with(Vec::new);
                let at = match bs.iter().position(|x| x.join) {
                    Some(i) => i,
                    None => {
                        bs.push(Boundary { join: true, ..Default::default() });
                        bs.len() - 1
                    }
                };
                for l in &j.lines {
                    bs[at].paths.push(l.to_vec());
                }
            }
        }
        for a in &j.adds {
            if let Some(&ri) = row_at.get(&a.wall) {
                if let Some(layer) = rows[ri].layers.as_mut().and_then(|ls| ls.iter_mut().find(|l| l.index == a.band)) {
                    layer.added.push(a.poly.clone());
                }
            }
        }
    }
    for g in &touched {
        let Some(&ri) = row_at.get(g) else { continue };
        let mine: Vec<Vec<V2>> = cuts.iter().find(|(c, _)| c == g).map(|(_, v)| v.clone()).unwrap_or_default();
        let row = &mut rows[ri];
        for layer in row.layers.iter_mut().flatten() {
            for c in &mine {
                layer.polys = layer.polys.iter().flat_map(|p| subtract_convex(p, c)).collect();
            }
            if !layer.added.is_empty() {
                let add = std::mem::take(&mut layer.added);
                layer.polys.extend(add);
            }
            layer.hatch = hatch_of(detail, scale, &layer.polys, layer.fill.as_deref(), layer.pattern_lines.as_deref());
        }
        if !mine.is_empty() {
            for b in row.boundaries.iter_mut().flatten() {
                if b.join {
                    continue;
                }
                let mut next: Vec<Vec<V2>> = Vec::new();
                for path in &b.paths {
                    if path.len() != 2 {
                        next.push(path.clone());
                        continue;
                    }
                    let mut segs: Vec<[V2; 2]> = vec![[path[0], path[1]]];
                    for c in &mine {
                        segs = segs.iter().flat_map(|s| segment_outside(*s, c)).collect();
                    }
                    next.extend(segs.into_iter().map(|s| s.to_vec()));
                }
                b.paths = next;
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------ output primitives
/// `layerPrimitives(wall, mark)`: the shared primitives for every output (fills, hatch lines, boundary lines). Cavities and `fill: none` emit
/// no paint. `mark(layer)` is what the sheet's legend says this fill is (the screen asks for none); `dash(kind, fallback)` is `dashFor`.
pub fn layer_primitives(row: &Row, mark: Option<&dyn Fn(&LayerOut) -> J>, dash: &dyn Fn(&str, &J) -> J) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    for l in row.layers.iter().flatten() {
        let lh = if l.fill.as_deref() != Some("none") && !l.polys.is_empty() { mark.map(|f| f(l)) } else { None };
        if l.fill.as_deref() != Some("none") && !l.polys.is_empty() {
            let mut o = json!({ "t": "fill", "polys": l.polys.iter().map(|p| p.iter().map(|q| json!([crate::js::jn(q[0]), crate::js::jn(q[1])])).collect::<Vec<_>>()).collect::<Vec<_>>(), "color": l.color });
            if let (Some(lh), Some(m)) = (lh, o.as_object_mut()) {
                m.insert("lh".into(), lh);
            }
            out.push(o);
        }
        for c in l.hatch.chunks(4) {
            let h = |k: usize| crate::js::jn(c.get(k).copied().unwrap_or(f64::NAN));
            out.push(json!({ "t": "line", "pts": [[h(0), h(1)], [h(2), h(3)]], "color": l.fill_color, "w": 0.10 }));
        }
    }
    for b in row.boundaries.iter().flatten() {
        for pts in &b.paths {
            let mut o = json!({ "t": "line", "pts": pts.iter().map(|q| json!([crate::js::jn(q[0]), crate::js::jn(q[1])])).collect::<Vec<_>>(),
                "color": b.color.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| "#333333".into()), "w": if b.membrane { 0.18 } else { 0.10 } });
            if let Some(m) = o.as_object_mut() {
                if b.membrane {
                    m.insert("dash".into(), dash("membrane", &json!([1.2, 0.6])));
                }
                if mark.is_some() {
                    m.insert("lk".into(), json!(if b.membrane { "membrane" } else { "layer-line" }));
                }
            }
            out.push(o);
        }
    }
    out
}
/// `parseInt(s, 16)`: the leading hex digits, NaN when there are none.
fn parse_hex(s: &str) -> f64 {
    let t = s.trim_start();
    let digits: String = t.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    if digits.is_empty() { f64::NAN } else { u64::from_str_radix(&digits, 16).map_or(f64::NAN, |v| v as f64) }
}
/// `colorRgb(color)`: `#rrggbb` as three 0..1 numbers
pub fn color_rgb(color: &str) -> [f64; 3] {
    let u: Vec<u16> = color.encode_utf16().collect();
    let part = |i: usize| -> f64 {
        let s = String::from_utf16_lossy(u.get(i..(i + 2).min(u.len())).unwrap_or(&[]));
        parse_hex(&s) / 255.0
    };
    [part(1), part(3), part(5)]
}

// ------------------------------------------------------------------------------------------------------------------ outlines of touching walls
/// `wallPlanEdges(rows)`: union only touching envelope pieces. Isolated finely tessellated arcs need no intersection search. Rings or
/// two-point boundary paths.
pub fn wall_plan_edges(rows: &[Row]) -> Vec<Vec<V2>> {
    let mut pieces: Vec<&Vec<V2>> = Vec::new();
    for w in rows {
        pieces.extend(w.pieces.iter());
        if let Some(jf) = &w.join_fill {
            pieces.extend(jf.iter()); // MW.1531: a joined element of the wall's material is one outline with it
        }
    }
    let boxes: Vec<[f64; 4]> = pieces
        .iter()
        .map(|p| {
            [
                m::min_of(p.iter().map(|q| q[0])),
                m::max_of(p.iter().map(|q| q[0])),
                m::min_of(p.iter().map(|q| q[1])),
                m::max_of(p.iter().map(|q| q[1])),
            ]
        })
        .collect();
    let mut seen = vec![false; pieces.len()];
    let mut out: Vec<Vec<V2>> = Vec::new();
    for i in 0..pieces.len() {
        if seen[i] {
            continue;
        }
        let mut group = vec![i];
        seen[i] = true;
        let mut k = 0;
        while k < group.len() {
            for j in 0..pieces.len() {
                if seen[j] {
                    continue;
                }
                let (a, b) = (boxes[group[k]], boxes[j]);
                if a[0] <= b[1] + 1e-6 && a[1] >= b[0] - 1e-6 && a[2] <= b[3] + 1e-6 && a[3] >= b[2] - 1e-6 {
                    seen[j] = true;
                    group.push(j);
                }
            }
            k += 1;
        }
        if group.len() == 1 {
            out.push(pieces[i].clone());
        } else {
            let polys: Vec<&Vec<V2>> = group.iter().map(|j| pieces[*j]).collect();
            for e in union_edges(&polys) {
                out.push(e.to_vec());
            }
        }
    }
    out
}

/// `edgeNeighbours(edges)` (#1995): for each edge, the edges (by index, ascending, itself too) whose boxes grown by 1e-6 of their length +
/// 1e-9 meet its own.
pub fn edge_neighbours(edges: &[[V2; 2]]) -> Vec<Vec<usize>> {
    let n = edges.len();
    let mut bx = vec![0.0f64; n * 4];
    let mut sum = 0.0;
    for (i, [a, b]) in edges.iter().enumerate() {
        let l = m::hypot(b[0] - a[0], b[1] - a[1]);
        let mg = 1e-6 * l + 1e-9;
        bx[4 * i] = m::min(a[0], b[0]) - mg;
        bx[4 * i + 1] = m::min(a[1], b[1]) - mg;
        bx[4 * i + 2] = m::max(a[0], b[0]) + mg;
        bx[4 * i + 3] = m::max(a[1], b[1]) + mg;
        sum += l;
    }
    let all = || (0..n).map(|_| (0..n).collect::<Vec<usize>>()).collect::<Vec<_>>();
    if !(sum > 0.0) || !bx.iter().all(|v| v.is_finite()) {
        return all();
    }
    let cell = m::max(sum / n as f64, 1e-3);
    let cx = |v: f64| (v / cell).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut wide: Vec<usize> = Vec::new();
    for i in 0..n {
        let (x0, y0, x1, y1) = (cx(bx[4 * i]), cx(bx[4 * i + 1]), cx(bx[4 * i + 2]), cx(bx[4 * i + 3]));
        if (x1 - x0 + 1) * (y1 - y0 + 1) > 4096 {
            wide.push(i);
            continue;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                grid.entry((x, y)).or_default().push(i);
            }
        }
    }
    let meet = |i: usize, j: usize| {
        bx[4 * i] <= bx[4 * j + 2] && bx[4 * j] <= bx[4 * i + 2] && bx[4 * i + 1] <= bx[4 * j + 3] && bx[4 * j + 1] <= bx[4 * i + 3]
    };
    let mut seen = vec![-1i64; n];
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut js: Vec<usize> = Vec::new();
        let mut take = |j: usize, js: &mut Vec<usize>| {
            if seen[j] != i as i64 {
                seen[j] = i as i64;
                if meet(i, j) {
                    js.push(j);
                }
            }
        };
        let (x0, y0, x1, y1) = (cx(bx[4 * i]), cx(bx[4 * i + 1]), cx(bx[4 * i + 2]), cx(bx[4 * i + 3]));
        if (x1 - x0 + 1) * (y1 - y0 + 1) > 4096 {
            for j in 0..n {
                take(j, &mut js);
            }
        } else {
            for x in x0..=x1 {
                for y in y0..=y1 {
                    if let Some(l) = grid.get(&(x, y)) {
                        for j in l {
                            take(*j, &mut js);
                        }
                    }
                }
            }
            for j in &wide {
                take(*j, &mut js);
            }
        }
        js.sort_unstable();
        out.push(js);
    }
    out
}

/// `insideOf(polys)` (#1995): p → inside any of the polygons (even-odd), testing only the polygons whose box holds p.
fn inside_of<'a>(polys: &'a [&'a Vec<V2>]) -> Box<dyn Fn(V2) -> bool + 'a> {
    let boxes: Vec<[f64; 4]> = polys
        .iter()
        .map(|p| {
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for q in p.iter() {
                if q[0] < x0 {
                    x0 = q[0];
                }
                if q[0] > x1 {
                    x1 = q[0];
                }
                if q[1] < y0 {
                    y0 = q[1];
                }
                if q[1] > y1 {
                    y1 = q[1];
                }
            }
            [x0, y0, x1, y1]
        })
        .collect();
    if !boxes.iter().all(|b| b.iter().all(|v| v.is_finite())) {
        return Box::new(move |p| polys.iter().any(|poly| m::in_poly(p[0], p[1], poly)));
    }
    let mut sum = 0.0;
    for b in &boxes {
        sum += m::max(b[2] - b[0], b[3] - b[1]);
    }
    let cell = m::max(sum / m::max(boxes.len() as f64, 1.0), 1e-3);
    let cx = move |v: f64| (v / cell).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut wide: Vec<usize> = Vec::new();
    for (i, b) in boxes.iter().enumerate() {
        let (x0, y0, x1, y1) = (cx(b[0]), cx(b[1]), cx(b[2]), cx(b[3]));
        if (x1 - x0 + 1) * (y1 - y0 + 1) > 4096 {
            wide.push(i);
            continue;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                grid.entry((x, y)).or_default().push(i);
            }
        }
    }
    Box::new(move |p: V2| {
        let hold = |i: usize| {
            let b = boxes[i];
            p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3] && m::in_poly(p[0], p[1], polys[i])
        };
        if let Some(l) = grid.get(&(cx(p[0]), cx(p[1]))) {
            if l.iter().any(|i| hold(*i)) {
                return true;
            }
        }
        wide.iter().any(|i| hold(*i))
    })
}

/// `unionEdges(polys)`: the boundary of a group of touching polygons as open segments (no node-grid quantization; endpoints keep their
/// binary64 coordinates).
pub fn union_edges(polys: &[&Vec<V2>]) -> Vec<[V2; 2]> {
    let mut edges: Vec<[V2; 2]> = Vec::new();
    for p in polys {
        for (i, a) in p.iter().enumerate() {
            edges.push([*a, p[(i + 1) % p.len()]]);
        }
    }
    // #1995: a big group (a whole level of walls) goes only where the tests can pass; small groups keep the plain loops.
    let big = edges.len() > 64;
    let others = if big { edge_neighbours(&edges) } else { Vec::new() };
    let inside: Box<dyn Fn(V2) -> bool> =
        if big { inside_of(polys) } else { Box::new(|p: V2| polys.iter().any(|poly| m::in_poly(p[0], p[1], poly))) };
    let mut out: Vec<[V2; 2]> = Vec::new();
    let mut seen_at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let cell_k = |p: V2, dx: i64, dy: i64| ((p[0] * 1e7).floor() as i64 + dx, (p[1] * 1e7).floor() as i64 + dy);
    let near = |x: V2, y: V2| m::hypot(x[0] - y[0], x[1] - y[1]) < 1e-7;
    for ei in 0..edges.len() {
        let [a, b] = edges[ei];
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = m::hypot(d[0], d[1]);
        if l < 1e-9 {
            continue;
        }
        let mut cuts: Vec<f64> = vec![0.0, 1.0];
        let candidates: Vec<[V2; 2]> = if big { others[ei].iter().map(|j| edges[*j]).collect() } else { edges.clone() };
        for [c, e] in candidates {
            let v = [e[0] - c[0], e[1] - c[1]];
            let ca = [c[0] - a[0], c[1] - a[1]];
            let den = d[0] * v[1] - d[1] * v[0];
            if den.abs() < 1e-12 * l * m::hypot(v[0], v[1]) {
                if (ca[0] * d[1] - ca[1] * d[0]).abs() > 1e-7 * l {
                    continue;
                }
                for q in [c, e] {
                    let t = ((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (l * l);
                    if t > 0.0 && t < 1.0 {
                        cuts.push(t);
                    }
                }
            } else {
                let t = (ca[0] * v[1] - ca[1] * v[0]) / den;
                let u = (ca[0] * d[1] - ca[1] * d[0]) / den;
                if t > 0.0 && t < 1.0 && u >= -1e-9 && u <= 1.0 + 1e-9 {
                    cuts.push(t);
                }
            }
        }
        cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        for i in 0..cuts.len().saturating_sub(1) {
            let (t0, t1) = (cuts[i], cuts[i + 1]);
            if (t1 - t0) * l < 1e-7 {
                continue;
            }
            let mid = [a[0] + d[0] * (t0 + t1) / 2.0, a[1] + d[1] * (t0 + t1) / 2.0];
            let h = m::min(0.001, (t1 - t0) * l / 4.0);
            let n = [-d[1] / l * h, d[0] / l * h];
            if inside([mid[0] + n[0], mid[1] + n[1]]) == inside([mid[0] - n[0], mid[1] - n[1]]) {
                continue;
            }
            let p = [a[0] + d[0] * t0, a[1] + d[1] * t0];
            let q = [a[0] + d[0] * t1, a[1] + d[1] * t1];
            let dupe = if !big {
                out.iter().any(|[x, y]| (near(p, *x) && near(q, *y)) || (near(p, *y) && near(q, *x)))
            } else {
                let mut found = false;
                'scan: for dx in -1..=1 {
                    for dy in -1..=1 {
                        if let Some(l) = seen_at.get(&cell_k(p, dx, dy)) {
                            for k in l {
                                let [x, y] = out[*k];
                                if (near(p, x) && near(q, y)) || (near(p, y) && near(q, x)) {
                                    found = true;
                                    break 'scan;
                                }
                            }
                        }
                    }
                }
                found
            };
            if !dupe {
                out.push([p, q]);
                if big {
                    let idx = out.len() - 1;
                    for r in [p, q] {
                        let l = seen_at.entry(cell_k(r, 0, 0)).or_default();
                        if !l.contains(&idx) {
                            l.push(idx);
                        }
                    }
                }
            }
        }
    }
    out
}
