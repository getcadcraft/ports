//! render-mc.js — ModelCraft's adapter for the shared renderer (0.5 RC.11): the parts that do not build three.js
//! geometry. `mc_sun` (the sun for a render), `cam_spec` (a camera spec from a saved camera), `mc_colors` and
//! `mc_flat_colors` (the colours on screen: the render dialog's looks table), `walk_posed` (walkShown with placements at
//! other matrices), and the small helpers `key_of` and `tile_of`.
//!
//! Not ported (three.js geometry objects, the page's material baker and renderer core): `buildMeshDef`, `buildDef`,
//! `scanDots`, `displacementOf`, `mcScene`.
//!
//! Spec gaps: `cam_spec` ignores a saved camera's `up` (this crate's camera has no rolled view); a node material's tile
//! size is its `size` (as the JS: an array, else [1, 1]).

use std::collections::HashMap;

use cc_m3d::def::{face_area, face_normal};
use cc_m3d::looks::color_key;
use cc_m3d::materials::material;
use cc_m3d::paint::{image_id, is_image_paint, is_material_paint};
use cc_m3d::vec::{IDENT, M4, invert, mmul};
use cc_m3d::{Def, Model};
use serde_json::Value;

use crate::camera::Camera;
use crate::js::{hypot, round};
use crate::sun::{When, sun_position};

pub const DEFAULT_FACE: &str = "#e6e3dc";

/// `keyOf(f, paint)`: a face's look: its own paint, else its placement's — a colour '#rrggbb', a library material
/// 'mat:<id>', 'img:<id>' for an imported texture, or 'default'.
pub fn key_of(face_color: Option<&str>, paint: Option<&str>) -> String {
    let p = face_color.filter(|c| !c.is_empty()).or(paint.filter(|c| !c.is_empty()));
    let Some(p) = p else { return "default".into() };
    if is_material_paint(p) {
        return if material(&p[4..]).is_some() { p.to_string() } else { "default".into() };
    }
    if is_image_paint(p) {
        return format!("img:{}", image_id(p));
    }
    color_key(Some(p)).unwrap_or_else(|| "default".into())
}

/// `tileOf(key)`: a material's tile size in metres (node materials: their output's; library: the texture's), [1, 1] otherwise.
pub fn tile_of(key: &str) -> [f64; 2] {
    let Some(m) = key.strip_prefix("mat:").and_then(material) else { return [1.0, 1.0] };
    if m.node {
        return m.size.unwrap_or([1.0, 1.0]);
    }
    m.tex.map_or([1.0, 1.0], |t| t.size)
}

fn num(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(d)
}

/// `mcSun(style, settings)`: the sun for this render: the model's place and date (Style › sun), with the render's own
/// date/time if set → a unit vector toward the sun, or None when it is down.
pub fn mc_sun(style: &Value, settings: &Value) -> Option<[f64; 3]> {
    let truthy = |v: Option<&Value>| {
        v.is_some_and(|x| !x.is_null() && x != &Value::Bool(false) && x.as_f64() != Some(0.0) && x.as_str() != Some(""))
    };
    let base_default = serde_json::json!({"month": 6, "day": 21, "hour": 15, "lat": 40, "lon": -105, "tz": -7});
    let base = if truthy(style.get("sun")) { style.get("sun").unwrap_or(&base_default) } else { &base_default };
    let over = settings.get("sun").filter(|s| truthy(Some(s)));
    let pick = |k: &str, d: f64| over.and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or_else(|| num(base, k, d));
    let w = When {
        month: pick("month", 6.0),
        day: pick("day", 21.0),
        hour: pick("hour", 12.0),
        lat: pick("lat", 40.0),
        lon: pick("lon", -105.0),
        tz: pick("tz", -7.0),
        year: pick("year", 2026.0),
    };
    let s = sun_position(&w);
    if s.up { Some(s.dir) } else { None }
}

/// A camera spec for the renderer: the camera's world matrix and its projection.
#[derive(Clone, Debug, PartialEq)]
pub struct CamSpec {
    pub world: M4,
    pub proj: M4,
}

/// `camSpec(state, radius, aspect)`: from a saved camera (the view's own state, or an animation's).
pub fn cam_spec(state: &Value, radius: f64, aspect: f64) -> CamSpec {
    let p3 = |k: &str| -> [f64; 3] {
        let a = state.get(k).and_then(Value::as_array);
        let g = |i: usize| a.and_then(|a| a.get(i)).and_then(Value::as_f64).unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    };
    let mut c = Camera::new();
    let fov = state.get("fov").and_then(Value::as_f64);
    let persp = state.get("persp").and_then(Value::as_bool);
    c.set(p3("eye"), p3("target"), fov, persp);
    c.set_size(1000.0 * aspect, 1000.0);
    c.clip(radius);
    CamSpec { world: invert(&c.view()), proj: c.proj() }
}

/// `mcColors(model)`: the colours on screen, most used first (faces counted; library materials and pictures left out).
pub fn mc_colors(model: &Model) -> Vec<(String, f64)> {
    let mut order: Vec<String> = Vec::new();
    let mut n: HashMap<String, f64> = HashMap::new();
    if let Some(root) = model.root() {
        let id = root.id.clone();
        model.walk_shown(&id, &IDENT, &mut |def, _m, _path, paint| {
            for f in def.faces.values() {
                if f.hidden {
                    continue;
                }
                let k = key_of(f.color.as_deref(), paint);
                if k.starts_with("mat:") || k.starts_with("img:") {
                    continue;
                }
                match n.get_mut(&k) {
                    Some(c) => *c += 1.0,
                    None => {
                        order.push(k.clone());
                        n.insert(k, 1.0);
                    }
                }
            }
            true
        });
    }
    let mut out: Vec<(String, f64)> = order
        .into_iter()
        .map(|k| {
            let c = n[&k];
            (k, c)
        })
        .collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `mcFlatColors(model, {minArea})`: the colours of the flat, upward-facing faces on screen (floors, paving, flat roofs,
/// the ground) with their area in m², largest first.
pub fn mc_flat_colors(model: &Model, min_area: f64) -> Vec<(String, f64)> {
    let mut order: Vec<String> = Vec::new();
    let mut n: HashMap<String, f64> = HashMap::new();
    if let Some(root) = model.root() {
        let root_id = root.id.clone();
        model.walk_shown(&root_id, &IDENT, &mut |def: &Def, m, path, paint| {
            if let Some(first) = path.first() {
                let tag = model.root().and_then(|r| r.insts.get(*first)).and_then(|i| i.tag.as_deref()).unwrap_or("");
                if tag.starts_with("Scene ") {
                    return false;
                }
            }
            for f in def.faces.values() {
                if f.hidden {
                    continue;
                }
                let nn = face_normal(def, f);
                let nz = m[2] * nn[0] + m[6] * nn[1] + m[10] * nn[2];
                let len = hypot(&[
                    m[2] * nn[0] + m[6] * nn[1] + m[10] * nn[2],
                    m[0] * nn[0] + m[4] * nn[1] + m[8] * nn[2],
                    m[1] * nn[0] + m[5] * nn[1] + m[9] * nn[2],
                ]);
                let len = if len == 0.0 || len.is_nan() { 1.0 } else { len };
                if nz / len < 0.98 {
                    continue;
                }
                let k = key_of(f.color.as_deref(), paint);
                if k.starts_with("mat:") || k.starts_with("img:") {
                    continue;
                }
                let s = libm::cbrt((m[0] * (m[5] * m[10] - m[6] * m[9])).abs());
                let a = face_area(def, f) * s * s;
                match n.get_mut(&k) {
                    Some(c) => *c += a,
                    None => {
                        order.push(k.clone());
                        n.insert(k, a);
                    }
                }
            }
            true
        });
    }
    let mut out: Vec<(String, f64)> = order
        .into_iter()
        .map(|k| {
            let a = n[&k];
            (k, a)
        })
        .filter(|(_, a)| *a >= min_area)
        .collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(k, a)| (k, round(a * 100.0) / 100.0)).collect()
}

/// `walkPosed(model, poses, cb)`: walkShown with some placements at other matrices; `poses` maps 'id/id/…' to that
/// placement's own matrix. `cb(def, world matrix, path, colour)`.
/// The callback of [`walk_posed`]: the definition, its world matrix, the path of placements and the inherited colour.
pub type PosedFn<'a> = dyn FnMut(&Def, &M4, &[f64], Option<&str>) + 'a;

pub fn walk_posed(model: &Model, poses: Option<&HashMap<String, M4>>, cb: &mut PosedFn<'_>) {
    let off = model.hidden_tags();
    struct Walk<'a> {
        model: &'a Model,
        poses: Option<&'a HashMap<String, M4>>,
        off: std::collections::HashSet<String>,
    }
    fn go(w: &Walk<'_>, def: &Def, m: &M4, path: &mut Vec<f64>, color: Option<&str>, depth: u32, cb: &mut PosedFn<'_>) {
        if depth > 32 {
            return;
        }
        cb(def, m, path, color);
        for (iid, inst) in def.insts.iter() {
            if inst.hidden || inst.tag.as_deref().is_some_and(|t| !t.is_empty() && w.off.contains(t)) {
                continue;
            }
            let Some(d) = w.model.def(&inst.def) else { continue };
            path.push(iid);
            let key = path.iter().map(|x| cc_m3d::js::num_str(*x)).collect::<Vec<_>>().join("/");
            let own = w.poses.and_then(|p| p.get(&key)).unwrap_or(&inst.m);
            let c = inst.color.as_deref().filter(|c| !c.is_empty()).or(color);
            go(w, d, &mmul(m, own), path, c, depth + 1, cb);
            path.pop();
        }
    }
    let w = Walk { model, poses, off };
    if let Some(root) = model.root() {
        go(&w, root, &IDENT, &mut Vec::new(), None, 0, cb);
    }
}
