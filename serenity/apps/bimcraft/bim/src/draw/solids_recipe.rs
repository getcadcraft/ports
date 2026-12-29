//! solids-model.js, the recipe of a free Solid (MW.1658) as plain numbers: `exactArea`, `cleanRecipe` (every refusal and what it makes whole),
//! `recipeVolume`, `toWorld`, `toLocal`, `crossV`. What writes and reads the solid in the model (`addSolid`, `readSolids`, `syncSolids`, …) stands on
//! project-materials.js, trim-section.js and solids-words.js and is not ported (see the ledger).

use serde_json::{Value as J, json};

use crate::draw::m;
use crate::draw::solids_shape::{
    MAX_TAPER, Pt, axis_side, extrude_mesh, max_taper, mesh_volume, offset_ring, outline_problem, outline_ring, ring_area, turn_volume,
};
use crate::draw::writer::round_d;

/// `CATEGORIES`: category → [IFC4 class, IFC 2x3 class]
pub const CATEGORIES: [(&str, [&str; 2]); 7] = [
    ("generic", ["IFCBUILDINGELEMENTPROXY", "IFCBUILDINGELEMENTPROXY"]),
    ("furniture", ["IFCFURNITURE", "IFCFURNISHINGELEMENT"]),
    ("column", ["IFCCOLUMN", "IFCCOLUMN"]),
    ("beam", ["IFCBEAM", "IFCBEAM"]),
    ("member", ["IFCMEMBER", "IFCMEMBER"]),
    ("plate", ["IFCPLATE", "IFCPLATE"]),
    ("footing", ["IFCFOOTING", "IFCFOOTING"]),
];
pub type V3 = [f64; 3];

pub fn cross_v(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> V3 {
    let h = m::hypot3(a[0], a[1], a[2]);
    let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn num(v: f64, d: f64) -> f64 {
    if v.is_finite() { v } else { d }
}

/// `exactArea(outline)`: the area (mm²) an outline encloses, arcs exactly.
pub fn exact_area(outline: &[Pt]) -> f64 {
    let flat: Vec<[f64; 2]> = outline.iter().map(|p| [p[0], p[1]]).collect();
    let mut a = ring_area(&flat);
    for (i, p) in outline.iter().enumerate() {
        if p[2] == 0.0 || p[2].is_nan() {
            continue;
        }
        let q = outline[(i + 1) % outline.len()];
        let (c, b) = (m::hypot(q[0] - p[0], q[1] - p[1]), p[2]);
        let th = 4.0 * b.atan();
        let r = c * (1.0 + b * b) / (4.0 * b.abs());
        a += r * r * (th - th.sin()) / 2.0;
    }
    a.abs()
}
/// What `spec.limit` holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub guid: String,
    pub point: V3,
    pub normal: V3,
    pub side: f64,
}
/// What `cleanRecipe(spec)` is given (NaN = not a number or missing).
#[derive(Clone, Debug, Default)]
pub struct RecipeSpec {
    pub kind: String,
    pub outline: Vec<Pt>,
    pub category: String,
    pub material: String,
    pub cut: bool,
    pub d1: f64,
    pub d2: f64,
    pub taper: f64,
    pub limit: Option<Limit>,
    pub axis: Vec<f64>,
    pub angle: Option<f64>,
}
/// A recipe made whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub turn: bool,
    pub outline: Vec<Pt>,
    pub category: String,
    pub material: String,
    pub cut: bool,
    pub d1: f64,
    pub d2: f64,
    pub taper: f64,
    pub limit: Option<Limit>,
    pub axis: [f64; 4],
    pub angle: f64,
}
impl Recipe {
    /// The record as the JavaScript writes it
    pub fn to_json(&self) -> J {
        let outline: Vec<J> = self
            .outline
            .iter()
            .map(|p| if p[2] != 0.0 && !p[2].is_nan() { json!([p[0], p[1], p[2]]) } else { json!([p[0], p[1]]) })
            .collect();
        let mut o = json!({ "v": 1, "kind": if self.turn { "turn" } else { "extrude" }, "outline": outline, "category": self.category, "material": self.material, "cut": self.cut });
        if let Some(map) = o.as_object_mut() {
            if self.turn {
                map.insert("axis".into(), json!(self.axis));
                map.insert("angle".into(), json!(self.angle));
            } else {
                map.insert("d1".into(), json!(self.d1));
                map.insert("d2".into(), json!(self.d2));
                map.insert("taper".into(), json!(self.taper));
                map.insert(
                    "limit".into(),
                    self.limit
                        .as_ref()
                        .map_or(J::Null, |l| json!({ "guid": l.guid, "point": l.point, "normal": l.normal, "side": l.side })),
                );
            }
        }
        o
    }
}
/// A refusal: the catalog key and, for a taper, the largest one that works.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub key: &'static str,
    pub max: Option<f64>,
}
fn refuse(key: &'static str) -> Refusal {
    Refusal { key, max: None }
}
/// `cleanRecipe(spec)`: a recipe made whole and checked
pub fn clean_recipe(spec: &RecipeSpec) -> Result<Recipe, Refusal> {
    let turn = spec.kind == "turn";
    let outline: Vec<Pt> = spec
        .outline
        .iter()
        .map(|p| [num(p[0], f64::NAN), num(p[1], f64::NAN), if p[2] != 0.0 && !p[2].is_nan() { num(p[2], 0.0) } else { 0.0 }])
        .collect();
    let bad = outline_problem(&outline);
    if !bad.is_empty() {
        return Err(refuse(if bad == "cross" { "model.err.solid.cross" } else { "model.err.solid.outline" }));
    }
    let category = if CATEGORIES.iter().any(|(k, _)| *k == spec.category) { spec.category.clone() } else { "generic".to_string() };
    let mut rec = Recipe {
        turn,
        outline: outline.clone(),
        category,
        material: spec.material.clone(),
        cut: spec.cut,
        d1: 0.0,
        d2: 0.0,
        taper: 0.0,
        limit: None,
        axis: [0.0; 4],
        angle: 0.0,
    };
    let ring = outline_ring(&outline);
    if !turn {
        rec.d1 = round_d(num(spec.d1, 0.0), 4);
        rec.d2 = round_d(num(spec.d2, 0.0), 4);
        rec.taper = round_d(num(spec.taper, 0.0), 4);
        if rec.d1 < 0.0 || rec.d2 < 0.0 || rec.d1 + rec.d2 < 1.0 {
            return Err(refuse("model.err.solid.depth"));
        }
        if rec.taper.abs() > MAX_TAPER {
            return Err(Refusal { key: "model.err.solid.taper", max: Some(MAX_TAPER) });
        }
        let reach = m::max(rec.d1, rec.d2);
        if rec.taper != 0.0 && offset_ring(&ring, reach * m::tan(rec.taper * std::f64::consts::PI / 180.0)).is_none() {
            return Err(Refusal { key: "model.err.solid.taper", max: Some(max_taper(&ring, reach)) });
        }
        rec.limit = spec.limit.as_ref().filter(|l| !l.guid.is_empty()).map(|l| Limit {
            guid: l.guid.clone(),
            point: l.point,
            normal: unit(l.normal),
            side: if l.side < 0.0 { -1.0 } else { 1.0 },
        });
    } else {
        let axis: Vec<f64> = spec.axis.iter().take(4).map(|v| num(*v, f64::NAN)).collect();
        rec.angle = round_d(num(spec.angle.unwrap_or(f64::NAN), 360.0), 4);
        if !(rec.angle > 0.01 && rec.angle <= 360.0) {
            return Err(refuse("model.err.solid.angle"));
        }
        if axis.len() != 4 || !axis.iter().all(|v| v.is_finite()) || m::hypot(axis[2] - axis[0], axis[3] - axis[1]) < 1.0 {
            return Err(refuse("model.err.solid.axis"));
        }
        rec.axis = [axis[0], axis[1], axis[2], axis[3]];
        if axis_side(&ring, Some(rec.axis)) == 0 {
            return Err(refuse("model.err.solid.axisside"));
        }
    }
    Ok(rec)
}
/// `recipeVolume(rec)`: the volume the recipe encloses (mm³), before anything cuts it.
pub fn recipe_volume(rec: &Recipe) -> f64 {
    if rec.turn {
        return turn_volume(&outline_ring(&rec.outline), rec.axis, rec.angle);
    }
    if rec.taper == 0.0 || rec.taper.is_nan() {
        return exact_area(&rec.outline) * (rec.d1 + rec.d2);
    }
    extrude_mesh(&outline_ring(&rec.outline), rec.d1, rec.d2, rec.taper).map_or(0.0, |mesh| mesh_volume(&mesh).abs())
}
/// A frame in the world (mm): origin, X (u), Y (v) and the plane's normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
}
/// `toWorld(F, u, v, z)`
pub fn to_world(f: &Frame, u: f64, v: f64, z: f64) -> V3 {
    [0, 1, 2].map(|k| f.o[k] + f.x[k] * u + f.y[k] * v + f.n[k] * z)
}
/// `toLocal(F, p)`
pub fn to_local(f: &Frame, p: V3) -> V3 {
    let d = [p[0] - f.o[0], p[1] - f.o[1], p[2] - f.o[2]];
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    [dot(d, f.x), dot(d, f.y), dot(d, f.n)]
}
