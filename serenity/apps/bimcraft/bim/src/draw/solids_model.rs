//! solids-model.js (MW.1658), the free Solid in the model: an outline drawn on any plane, extruded or turned about an axis, optionally a cut.
//!
//! One element (`IfcBuildingElementProxy`, or the class of its category), ObjectType `CadCraft.Solid`, contained in its level, its placement the
//! drawing plane itself. The recipe is the `CadCraft_Solid` pset's `Recipe` (JSON, see `solids_recipe.rs`). [`add_solid`], [`change_solid`],
//! [`move_solid`], [`remove_solids`] (inside a change), [`read_solids`], [`measure_limit`] ("up to a face"), [`face_at`], [`face_along`] and
//! [`sync_solids`] (the one hidden cutting solid of a cut solid, and "up to a face" measured again).
//!
//! The refusals are `JsErr` with the catalog key as text, as the JavaScript's `new Error(key)`; a taper's `{max}` fill is not carried (read it
//! with `clean_recipe`). `addDerivedSync(syncSolids)` has no list to join here: the caller of `sync_cutters` calls [`sync_solids`] as well.
//! `addTrimSource(...)` of the file is [`trim_source`], which `trim_section::section_trims` calls.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::cutters_geo::{self as cg, CutterSpec};
use crate::draw::levels::read_levels;
use crate::draw::m;
use crate::draw::solids_recipe::{CATEGORIES, Frame, Limit, Recipe, RecipeSpec, V3, clean_recipe, cross_v, recipe_volume, to_world};
use crate::draw::solids_shape::{extrude_mesh, outline_ring};
use crate::draw::solids_words::solid_text;
use crate::draw::wall_assemblies::read_materials;
use crate::draw::writer::{W, inv4j, key_err, round_d, row, scale_t};
use crate::util::apply4;
use crate::wapi::{JV, P};

pub const SOLID_PSET: &str = "CadCraft_Solid";
pub const SOLID_TYPE: &str = "CadCraft.Solid";
const QTO: &str = "Qto_BuildingElementProxyQuantities";

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn hyp(a: V3) -> f64 {
    m::hypot3(a[0], a[1], a[2])
}
fn unit(a: V3) -> V3 {
    let h = hyp(a);
    let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn refuse<T>(key: &str) -> R<T> {
    Err(key_err(key))
}
fn mat_err(e: crate::draw::wall_assemblies::AsmErr) -> JsErr {
    JsErr(e.message)
}

/// A solid as `readSolids` gives it.
#[derive(Clone, Debug)]
pub struct Solid {
    pub id: Id,
    pub guid: String,
    pub name: String,
    /// the level's GlobalId ('' = none)
    pub storey: String,
    pub level: String,
    pub frame: Frame,
    pub rec: Recipe,
    /// m³ (only when asked for)
    pub volume: Option<f64>,
    /// '' | 'gone' | 'behind' | 'flat'
    pub limit_state: &'static str,
}

// ------------------------------------------------------------------------------------------------------------- recipe <-> spec
/// The `spec` that `{ ...rec }` is for `cleanRecipe`.
pub fn spec_of(rec: &Recipe) -> RecipeSpec {
    RecipeSpec {
        kind: if rec.turn { "turn" } else { "extrude" }.to_string(),
        outline: rec.outline.clone(),
        category: rec.category.clone(),
        material: rec.material.clone(),
        cut: rec.cut,
        d1: if rec.turn { f64::NAN } else { rec.d1 },
        d2: if rec.turn { f64::NAN } else { rec.d2 },
        taper: if rec.turn { f64::NAN } else { rec.taper },
        limit: rec.limit.clone(),
        axis: if rec.turn { rec.axis.to_vec() } else { Vec::new() },
        angle: if rec.turn { Some(rec.angle) } else { None },
    }
}
/// JavaScript's `Number(v)` of a JSON value
fn jn(v: &J) -> f64 {
    match v {
        J::Null => 0.0,
        J::String(s) => crate::js::str_num(s),
        J::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        J::Bool(b) => f64::from(u8::from(*b)),
        J::Array(a) => match a.len() {
            0 => 0.0,
            1 => jn(&a[0]),
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}
fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn v3_of(v: Option<&J>) -> Option<V3> {
    let a = v?.as_array()?;
    let g = |i: usize| a.get(i).map_or(f64::NAN, jn);
    Some([g(0), g(1), g(2)])
}
/// `JSON.parse(text)` as the spec of `cleanRecipe` (None when the JavaScript would throw: not JSON, or a limit without a point or normal).
pub fn spec_from_json(text: &str) -> Option<RecipeSpec> {
    let j: J = serde_json::from_str(text).ok()?;
    let o = j.as_object()?;
    let outline: Vec<[f64; 3]> = match o.get("outline") {
        Some(J::Array(a)) => a
            .iter()
            .map(|p| {
                let g = |i: usize| p.get(i).map_or(f64::NAN, jn);
                [g(0), g(1), if truthy(p.get(2)) { g(2) } else { 0.0 }]
            })
            .collect(),
        _ => Vec::new(),
    };
    let limit = match o.get("limit") {
        Some(l) if truthy(l.get("guid")) => Some(Limit {
            guid: l.get("guid").map(|g| g.as_str().map_or_else(|| g.to_string(), str::to_string)).unwrap_or_default(),
            point: v3_of(l.get("point"))?,
            normal: unit(v3_of(l.get("normal"))?),
            side: l.get("side").map_or(f64::NAN, jn),
        }),
        _ => None,
    };
    Some(RecipeSpec {
        kind: o.get("kind").and_then(J::as_str).unwrap_or("").to_string(),
        outline,
        category: o.get("category").and_then(J::as_str).unwrap_or("").to_string(),
        material: match o.get("material") {
            Some(J::String(s)) => s.clone(),
            Some(J::Number(n)) => crate::js::num_str(n.as_f64().unwrap_or(f64::NAN)),
            Some(J::Bool(b)) => b.to_string(),
            _ => String::new(),
        },
        cut: truthy(o.get("cut")),
        d1: o.get("d1").map_or(f64::NAN, jn),
        d2: o.get("d2").map_or(f64::NAN, jn),
        taper: o.get("taper").map_or(f64::NAN, jn),
        limit,
        axis: match o.get("axis") {
            Some(J::Array(a)) => a.iter().map(jn).collect(),
            _ => Vec::new(),
        },
        angle: o.get("angle").map(jn),
    })
}

// ------------------------------------------------------------------------------------------------------------- frames
/// `frameOfLp(w, lp)`: the world mm frame of a placement.
pub fn frame_of_lp(w: &mut W<'_>, lp: Id) -> R<Frame> {
    let mm = w.unit_mm;
    let mtx = scale_t(&w.api.world(lp)?, mm);
    let x = unit([mtx[0], mtx[1], mtx[2]]);
    let n = unit([mtx[8], mtx[9], mtx[10]]);
    Ok(Frame { o: [mtx[12], mtx[13], mtx[14]], x, y: cross_v(n, x), n })
}
/// A frame as a caller gives it (`{ o, x, n }`); NaN = not a number.
#[derive(Clone, Copy, Debug)]
pub struct FrameIn {
    pub o: V3,
    pub x: V3,
    pub n: V3,
}
/// `frameCheck(f)`
pub fn frame_check(f: Option<&FrameIn>) -> R<Frame> {
    let Some(f) = f.filter(|f| [f.o, f.x, f.n].iter().all(|v| v.iter().all(|c| c.is_finite()))) else {
        return refuse("model.err.wp.plane");
    };
    let n = unit(f.n);
    let k = dot(f.x, n);
    let x = unit(sub(f.x, n.map(|v| v * k)));
    Ok(Frame { o: f.o, x, y: cross_v(n, x), n })
}
fn centroid(outline: &[[f64; 3]]) -> [f64; 2] {
    let r = outline_ring(outline);
    let n = r.len() as f64;
    [r.iter().map(|p| p[0]).sum::<f64>() / n, r.iter().map(|p| p[1]).sum::<f64>() / n]
}

/// `setPlacement(w, lpId, F)`: the element's frame written into its placement, in the axes of its parent placement.
pub fn set_placement(w: &mut W<'_>, lp_id: Id, f: &Frame) -> R<()> {
    let mut lp = w.touch(lp_id)?;
    let old = lp.a("RelativePlacement").href();
    let (mut o, mut n, mut x) = (f.o, f.n, f.x);
    if let Some(rel) = lp.a("PlacementRelTo").href() {
        let mm = w.unit_mm;
        let si = inv4j(&scale_t(&w.api.world(rel)?, mm))?;
        let o0 = apply4(&si, 0.0, 0.0, 0.0);
        let d = |v: V3| sub(apply4(&si, v[0], v[1], v[2]), o0);
        o = apply4(&si, f.o[0], f.o[1], f.o[2]);
        n = d(f.n);
        x = d(f.x);
    }
    let ax = w.axis_frame(o, unit(n), unit(x))?;
    lp.set("RelativePlacement", JV::H(ax));
    w.write(&mut lp)?;
    if let Some(o) = old {
        w.drop_tree(o)?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------------------- writing
/// `writeBody(w, id, rec)`
pub fn write_body(w: &mut W<'_>, id: Id, rec: &Recipe) -> R<()> {
    let outline: Vec<[f64; 3]> = rec.outline.clone();
    let item;
    let mut ty = "SweptSolid";
    if rec.turn {
        let [u0, v0, u1, v1] = rec.axis;
        let l = m::hypot(u1 - u0, v1 - v0);
        let (px, py) = (round_d(w.u(u0), 6), round_d(w.u(v0), 6));
        let p = w.point3(px, py, 0.0)?;
        let d = w.dir3(round_d((u1 - u0) / l, 12), round_d((v1 - v0) / l, 12), 0.0)?;
        let axis = w.make("IFCAXIS1PLACEMENT", vec![JV::H(p), JV::H(d)])?;
        let curve = crate::family_model::profile_curve(w, &outline, false)?;
        let prof = w.make("IFCARBITRARYCLOSEDPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(curve)])?;
        let fr = w.axis_frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?;
        let k = crate::family_model::angle_k(w)?;
        item = w.make(
            "IFCREVOLVEDAREASOLID",
            vec![JV::H(prof), JV::H(fr), JV::H(axis), JV::Num(round_d(rec.angle * std::f64::consts::PI / 180.0 * k, 9))],
        )?;
    } else if rec.taper == 0.0 || rec.taper.is_nan() {
        let curve = crate::family_model::profile_curve(w, &outline, false)?;
        let prof = w.make("IFCARBITRARYCLOSEDPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::H(curve)])?;
        let fr = w.axis_frame([0.0, 0.0, -rec.d2], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?;
        item = w.extrude_at(prof, fr, rec.d1 + rec.d2, [0.0, 0.0, 1.0])?;
    } else {
        let Some(mesh) = extrude_mesh(&outline_ring(&outline), rec.d1, rec.d2, rec.taper) else {
            return Err(JsErr("TypeError: Cannot read properties of null (reading 'positions')".into()));
        };
        let b = crate::mep_write::mesh_body_items(w, &mesh.positions, &mesh.indices)?;
        let Some(first) = b.items.first().copied() else { return Err(JsErr("TypeError: no body item".into())) };
        item = first;
        ty = b.ty;
    }
    let rp = w.rep("body", "Body", ty, &[item])?;
    w.set_shape(id, &[rp])?;
    // a cut is a tool: drawn see-through, like a cutting solid's ghost
    let mat_color = if rec.material.is_empty() {
        None
    } else {
        read_materials(w, &[])
            .map_err(mat_err)?
            .iter()
            .find(|x| x.get("id").and_then(J::as_str) == Some(rec.material.as_str()))
            .and_then(|x| x.get("color").and_then(J::as_str).map(str::to_string))
    };
    let is_hex = |s: &str| s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit());
    let hex = if rec.cut {
        "#d9534f".to_string()
    } else {
        match mat_color {
            Some(c) if is_hex(&c) => c,
            _ => "#b8b2a6".to_string(),
        }
    };
    let rgb = [1usize, 3, 5].map(|i| f64::from(u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0)) / 255.0);
    let style =
        w.surface_style(&format!("{}{hex}", if rec.cut { "Solid cut " } else { "Solid " }), rgb, if rec.cut { 0.85 } else { 0.0 })?;
    w.style_item(item, style)?;
    Ok(())
}
/// `writeProps(w, id, rec)`
pub fn write_props(w: &mut W<'_>, id: Id, rec: &Recipe) -> R<()> {
    w.upsert_pset(
        id,
        SOLID_PSET,
        &[
            row("Recipe", "IFCTEXT", P::s(&crate::libitem::js_stringify(&rec.to_json()))),
            row("Cut", "IFCLABEL", P::s(if rec.cut { "yes" } else { "no" })),
        ],
    )?;
    w.upsert_qto(id, QTO, &[("NetVolume".to_string(), "volume", recipe_volume(rec))])?;
    Ok(())
}
/// `setMaterial(w, id, rec)`
pub fn set_material(w: &mut W<'_>, id: Id, rec: &Recipe) -> R<()> {
    let had = w.material_rel(id)?;
    let name = if rec.material.is_empty() {
        String::new()
    } else {
        let all = read_materials(w, &[]).map_err(mat_err)?;
        all.iter()
            .find(|x| x.get("id").and_then(J::as_str) == Some(rec.material.as_str()))
            .and_then(|x| x.get("name").and_then(J::as_str).filter(|s| !s.is_empty()).map(str::to_string))
            .unwrap_or_else(|| rec.material.clone())
    };
    if let Some((rel, def)) = had {
        let cur = match def.map(|d| w.line(d)).transpose()?.flatten() {
            Some(l) => l.a("Name").val_str(),
            None => None,
        };
        if cur.as_deref() == Some(name.as_str()) {
            return Ok(());
        }
        let mut r = w.touch(rel)?;
        let keep: Vec<JV> = r.a("RelatedObjects").hrefs().into_iter().filter(|h| id_key(*h) != id_key(id)).map(JV::H).collect();
        if keep.is_empty() {
            w.drop_product(&[rel])?;
        } else {
            r.set("RelatedObjects", JV::L(keep));
            w.write(&mut r)?;
        }
    }
    if !name.is_empty() {
        let mat = w.material(&name)?;
        w.associate_material(id, mat)?;
    }
    Ok(())
}
/// `makeElement(w, guid, name, rec, storey, F)`
pub fn make_element(w: &mut W<'_>, guid: &str, name: &str, rec: &Recipe, storey: Id, f: &Frame) -> R<Id> {
    let idx = if w.v4 { 0 } else { 1 };
    let cls = CATEGORIES.iter().find(|(k, _)| *k == rec.category).map_or("IFCBUILDINGELEMENTPROXY", |(_, c)| c[idx]);
    let sl = w.must(storey)?;
    let parent =
        sl.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: Cannot read properties of null (reading 'value')".into()))?;
    let fr = w.axis_frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?;
    let lp = w.make("IFCLOCALPLACEMENT", vec![JV::H(parent), JV::H(fr)])?;
    let extra: Vec<JV> = if cls == "IFCFURNISHINGELEMENT" {
        vec![]
    } else if w.v4 || cls == "IFCBUILDINGELEMENTPROXY" {
        vec![JV::Null]
    } else if cls == "IFCFOOTING" {
        vec![JV::e("NOTDEFINED")]
    } else {
        vec![]
    };
    let mut args = vec![w.gid_jv(guid), w.owner_history(), w.l(name), JV::Null, w.l(SOLID_TYPE), JV::H(lp), JV::Null, JV::Null];
    args.extend(extra);
    let id = w.make(cls, args)?;
    w.note_guid(guid, id);
    w.contain(id, storey)?;
    set_placement(w, lp, f)?;
    Ok(id)
}
fn storey_of_guid(w: &mut W<'_>, guid: &str) -> R<Id> {
    match read_levels(w)?.into_iter().find(|l| l.guid.as_deref() == Some(guid)) {
        Some(l) => Ok(l.id),
        None => refuse("model.err.nolevel"),
    }
}

/// What `addSolid(w, spec)` is given: the recipe's fields and `{ storey (GlobalId), frame { o, x, n }, name?, guid? }`.
#[derive(Clone, Debug, Default)]
pub struct SolidSpec {
    pub recipe: RecipeSpec,
    pub storey: String,
    pub frame: Option<FrameIn>,
    pub name: Option<String>,
    pub guid: Option<String>,
}
/// `addSolid(w, spec)` → (id, guid)
pub fn add_solid(w: &mut W<'_>, spec: &SolidSpec) -> R<(Id, String)> {
    let mut rec = clean_recipe(&spec.recipe).or_else(|e| refuse(e.key))?;
    let storey = storey_of_guid(w, &spec.storey)?;
    let f = frame_check(spec.frame.as_ref())?;
    let guid = match spec.guid.as_deref().filter(|g| !g.is_empty()) {
        Some(g) => g.to_string(),
        None => w.guid().val_str().unwrap_or_default(),
    };
    let name = match spec.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => solid_text("model.solid.name", &[]),
    };
    let id = make_element(w, &guid, &name, &rec, storey, &f)?;
    if rec.limit.is_some() {
        let mm = measure_limit(w, &f, &rec)?;
        if !mm.state.is_empty() {
            return refuse("model.err.solid.face");
        }
        mm.apply(&mut rec);
    }
    write_body(w, id, &rec)?;
    write_props(w, id, &rec)?;
    set_material(w, id, &rec)?;
    Ok((id, guid))
}

// ------------------------------------------------------------------------------------------------------------- reading
fn elements_of_solids(w: &mut W<'_>) -> R<Vec<(Id, P)>> {
    let mut seen: HashSet<u64> = HashSet::new();
    let mut out = Vec::new();
    for (_, pair) in CATEGORIES {
        for cls in pair {
            for id in w.ids(cls) {
                if !seen.insert(id_key(id)) {
                    continue;
                }
                if let Some(ps) = w.read_pset(id, SOLID_PSET)?
                    && let Some(r) = ps.get("Recipe").filter(|r| r.truthy())
                {
                    out.push((id, r.clone()));
                }
            }
        }
    }
    Ok(out)
}
/// `readSolids(w, { measure })`
pub fn read_solids(w: &mut W<'_>, measure: bool) -> R<Vec<Solid>> {
    let list = elements_of_solids(w)?;
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let levels: HashMap<u64, _> = read_levels(w)?.into_iter().map(|l| (id_key(l.id), l)).collect();
    let storeys = w.storey_of()?;
    let mut out = Vec::new();
    for (id, recipe) in list {
        let Some(rec) = spec_from_json(&recipe.string()).and_then(|s| clean_recipe(&s).ok()) else { continue };
        let l = w.must(id)?;
        let Some(lp) = l.a("ObjectPlacement").href() else { continue };
        let storey_id = storeys.get(&id_key(id)).copied();
        let frame = frame_of_lp(w, lp)?;
        let lv = storey_id.and_then(|s| levels.get(&id_key(s)));
        let mut s = Solid {
            id,
            guid: l.a("GlobalId").val_str().unwrap_or_default(),
            name: l.a("Name").text_or_empty(),
            storey: lv.and_then(|l| l.guid.clone()).unwrap_or_default(),
            level: lv.map(|l| l.name.clone()).unwrap_or_default(),
            frame,
            rec,
            volume: None,
            limit_state: "",
        };
        if measure {
            s.volume = Some(match cg::volume_of(w, id)? {
                None => recipe_volume(&s.rec) / 1e9,
                Some(v) => v,
            });
        }
        s.limit_state = if s.rec.limit.is_some() { measure_limit(w, &s.frame, &s.rec)?.state } else { "" };
        out.push(s);
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------------------- up to a face
struct Facet {
    t: [V3; 3],
    n: V3,
}
fn facets(w: &mut W<'_>, guid: &str) -> R<Vec<Facet>> {
    let Some(id) = w.product_by_guid(guid)? else { return Ok(Vec::new()) };
    if w.line(id)?.is_none() {
        return Ok(Vec::new());
    }
    Ok(cg::world_tris(w, id)?
        .into_iter()
        .filter_map(|t| {
            let n = cross_v(sub(t[1], t[0]), sub(t[2], t[0]));
            let l = hyp(n);
            (l > 1e-6).then(|| Facet { t, n: n.map(|v| v / l) })
        })
        .collect())
}
struct Hit {
    s: f64,
    point: V3,
    normal: V3,
}
/// `lineHit`: where the line p + s·d meets the triangle's plane, and whether that point is inside it.
fn line_hit(f: &Facet, p: V3, d: V3) -> Option<Hit> {
    let den = dot(f.n, d);
    if den.abs() < 0.05 {
        return None;
    }
    let s = dot(sub(f.t[0], p), f.n) / den;
    let q = [p[0] + d[0] * s, p[1] + d[1] * s, p[2] + d[2] * s];
    for i in 0..3 {
        let (a, b) = (f.t[i], f.t[(i + 1) % 3]);
        if dot(cross_v(sub(b, a), sub(q, a)), f.n) < -1e-3 * hyp(sub(b, a)) {
            return None;
        }
    }
    Some(Hit { s, point: q, normal: f.n })
}
/// `faceAt(w, guid, p)`: the flat face of an element under a point picked on it (3D).
pub fn face_at(w: &mut W<'_>, guid: &str, p: V3) -> R<Option<(V3, V3)>> {
    let mut best: Option<Hit> = None;
    for f in facets(w, guid)? {
        if let Some(h) = line_hit(&f, p, f.n)
            && best.as_ref().is_none_or(|b| h.s.abs() < b.s.abs())
        {
            best = Some(h);
        }
    }
    Ok(best.filter(|b| b.s.abs() < 50.0).map(|b| (b.point, b.normal)))
}
/// `faceAlong(w, guid, from, dir, { near })`: the first face of an element met going from `from` along `dir`: the face turned towards the start.
pub fn face_along(w: &mut W<'_>, guid: &str, from: V3, dir: V3, near: bool) -> R<Option<(V3, V3)>> {
    let all = facets(w, guid)?;
    let mut best: Option<Hit> = None;
    for f in &all {
        if dot(f.n, dir) > -0.05 {
            continue;
        }
        if let Some(h) = line_hit(f, from, dir)
            && h.s > 0.5
            && best.as_ref().is_none_or(|b| h.s < b.s)
        {
            best = Some(h);
        }
    }
    if let Some(b) = best {
        return Ok(Some((b.point, b.normal)));
    }
    if near {
        for f in &all {
            if dot(f.n, dir) > -0.99 {
                continue;
            }
            let s = dot(sub(f.t[0], from), dir);
            if s > 0.5 && best.as_ref().is_none_or(|b| s < b.s) {
                best = Some(Hit { s, point: [0, 1, 2].map(|k| from[k] + dir[k] * s), normal: f.n });
            }
        }
    }
    Ok(best.map(|b| (b.point, b.normal)))
}
/// What `measureLimit` found: a state ('' = measured) and what it changes in the recipe.
#[derive(Clone, Debug, Default)]
pub struct Measured {
    pub state: &'static str,
    pub d1: Option<f64>,
    pub d2: Option<f64>,
    pub limit: Option<Limit>,
}
impl Measured {
    /// `Object.assign(rec, m.rec)`
    pub fn apply(&self, rec: &mut Recipe) {
        if let Some(d) = self.d1 {
            rec.d1 = d;
        }
        if let Some(d) = self.d2 {
            rec.d2 = d;
        }
        if let Some(l) = &self.limit {
            rec.limit = Some(l.clone());
        }
    }
}
fn state_only(state: &'static str) -> Measured {
    Measured { state, ..Measured::default() }
}
/// `measureLimit(w, s)`: the depth "up to the face" now. state: '' (measured), 'gone' (no element or no such flat face), 'behind' (the face is on
/// the other side of the drawing plane), 'flat' (the face runs along the extrusion). Anything but '' keeps the last depth.
pub fn measure_limit(w: &mut W<'_>, frame: &Frame, rec: &Recipe) -> R<Measured> {
    let Some(l) = &rec.limit else { return Ok(state_only("")) };
    let n = unit(l.normal);
    let same: Vec<Facet> = facets(w, &l.guid)?.into_iter().filter(|f| dot(f.n, n) > 0.99).collect();
    if same.is_empty() {
        return Ok(state_only("gone"));
    }
    let mut hit: Option<Hit> = None;
    for f in &same {
        if let Some(h) = line_hit(f, l.point, n)
            && hit.as_ref().is_none_or(|b| h.s.abs() < b.s.abs())
        {
            hit = Some(h);
        }
    }
    if hit.is_none() {
        // the element was moved sideways: the nearest face turned the same way
        let mut best_d = f64::INFINITY;
        for f in &same {
            let sh = dot(sub(f.t[0], l.point), f.n);
            let d = hyp(sub(f.t[0], l.point));
            if hit.is_none() || d < best_d {
                best_d = d;
                hit = Some(Hit { s: 0.0, point: [0, 1, 2].map(|k| l.point[k] + f.n[k] * sh), normal: f.n });
            }
        }
    }
    let Some(hit) = hit else { return Ok(state_only("gone")) };
    let den = dot(frame.n, hit.normal);
    if den.abs() < 0.1 {
        return Ok(state_only("flat"));
    }
    let [cu, cv] = centroid(&rec.outline);
    let c = to_world(frame, cu, cv, 0.0);
    let t = dot(sub(hit.point, c), hit.normal) / den;
    if !(t * l.side > 1.0) {
        return Ok(state_only("behind"));
    }
    let depth = round_d(t.abs(), 4);
    let lim =
        Limit { guid: l.guid.clone(), point: hit.point.map(|v| round_d(v, 3)), normal: hit.normal.map(|v| round_d(v, 9)), side: l.side };
    Ok(Measured { state: "", d1: (l.side > 0.0).then_some(depth), d2: (l.side <= 0.0).then_some(depth), limit: Some(lim) })
}

// ------------------------------------------------------------------------------------------------------------- changing
fn by_solid(w: &mut W<'_>, guid: &str) -> R<Solid> {
    match read_solids(w, false)?.into_iter().find(|x| x.guid == guid) {
        Some(s) => Ok(s),
        None => refuse("model.err.gone"),
    }
}
/// What `changeSolid(w, guid, ch)` is given: any of the recipe's fields (`None` = not given), a frame and a name.
#[derive(Clone, Debug, Default)]
pub struct SolidChange {
    pub kind: Option<String>,
    pub outline: Option<Vec<[f64; 3]>>,
    pub d1: Option<f64>,
    pub d2: Option<f64>,
    pub taper: Option<f64>,
    /// `Some(None)` = `limit: null`
    pub limit: Option<Option<Limit>>,
    pub axis: Option<Vec<f64>>,
    pub angle: Option<f64>,
    pub category: Option<String>,
    pub material: Option<String>,
    pub cut: Option<bool>,
    pub frame: Option<FrameIn>,
    pub name: Option<String>,
}
/// `changeSolid(w, guid, ch)` → (id, guid)
pub fn change_solid(w: &mut W<'_>, guid: &str, ch: &SolidChange) -> R<(Id, String)> {
    let s = by_solid(w, guid)?;
    let mut spec = spec_of(&s.rec);
    if let Some(v) = &ch.kind {
        spec.kind = v.clone();
    }
    if let Some(v) = &ch.outline {
        spec.outline = v.clone();
    }
    if let Some(v) = ch.d1 {
        spec.d1 = v;
    }
    if let Some(v) = ch.d2 {
        spec.d2 = v;
    }
    if let Some(v) = ch.taper {
        spec.taper = v;
    }
    if let Some(v) = &ch.limit {
        spec.limit = v.clone();
    }
    if let Some(v) = &ch.axis {
        spec.axis = v.clone();
    }
    if let Some(v) = ch.angle {
        spec.angle = Some(v);
    }
    if let Some(v) = &ch.category {
        spec.category = v.clone();
    }
    if let Some(v) = &ch.material {
        spec.material = v.clone();
    }
    if let Some(v) = ch.cut {
        spec.cut = v;
    }
    if (ch.d1.is_some() || ch.d2.is_some())
        && let Some(l) = &s.rec.limit
        && (if l.side > 0.0 { ch.d1.is_some() } else { ch.d2.is_some() })
        && ch.limit.is_none()
    {
        spec.limit = None; // a typed depth replaces "up to a face"
    }
    let mut rec = clean_recipe(&spec).or_else(|e| refuse(e.key))?;
    let f = if ch.frame.is_some() { frame_check(ch.frame.as_ref())? } else { s.frame };
    crate::pin_core::pin_guard(w, s.id)?;
    if rec.limit.is_some() {
        let mm = measure_limit(w, &f, &rec)?;
        if !mm.state.is_empty() && matches!(ch.limit, Some(Some(_))) {
            return refuse("model.err.solid.face");
        }
        mm.apply(&mut rec);
    }
    let mut id = s.id;
    if rec.category != s.rec.category {
        // another class: the same element (GlobalId) written again
        let storey = w.storey_of()?.get(&id_key(s.id)).copied();
        w.drop_product(&[s.id])?;
        let Some(storey) = storey else { return Err(JsErr("TypeError: no storey".into())) };
        id = make_element(w, guid, ch.name.as_deref().unwrap_or(&s.name), &rec, storey, &f)?;
    } else if ch.frame.is_some() {
        let lp = w.must(id)?.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: no placement".into()))?;
        set_placement(w, lp, &f)?;
    }
    write_body(w, id, &rec)?;
    write_props(w, id, &rec)?;
    set_material(w, id, &rec)?;
    if let Some(n) = ch.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        let mut l = w.touch(id)?;
        l.set("Name", w.l(n));
        w.write(&mut l)?;
    }
    Ok((id, guid.to_string()))
}
/// `moveSolid(w, guid, by)`
pub fn move_solid(w: &mut W<'_>, guid: &str, by: V3) -> R<(Id, String)> {
    let s = by_solid(w, guid)?;
    let fr = FrameIn { o: [0, 1, 2].map(|k| s.frame.o[k] + if by[k].is_nan() { 0.0 } else { by[k] }), x: s.frame.x, n: s.frame.n };
    change_solid(w, guid, &SolidChange { frame: Some(fr), ..SolidChange::default() })
}
/// `removeSolids(w, guids)` → how many
pub fn remove_solids(w: &mut W<'_>, guids: &[String]) -> R<usize> {
    let list: Vec<Solid> = read_solids(w, false)?.into_iter().filter(|s| guids.contains(&s.guid)).collect();
    let cutters: Vec<String> =
        crate::draw::cutters_read::read_cutters(w)?.into_iter().filter(|c| guids.contains(&c.of_solid)).map(|c| c.guid).collect();
    if !cutters.is_empty() {
        cg::remove_cutters(w, &cutters)?;
    }
    for s in &list {
        crate::pin_core::pin_guard(w, s.id)?;
    }
    if !list.is_empty() {
        w.drop_product(&list.iter().map(|s| s.id).collect::<Vec<_>>())?;
    }
    Ok(list.len())
}

// ------------------------------------------------------------------------------------------------------------- the sync
fn signature(rec: &Recipe) -> String {
    crate::libitem::js_stringify(&json!([rec.d1, rec.d2, rec.limit.as_ref().map(|l| l.point)]))
}
/// `syncSolids(w)` → how many changed: "up to a face" measured again, and every cut solid has its one hidden cutting solid (and no other has).
pub fn sync_solids(w: &mut W<'_>) -> R<usize> {
    let mut changed = 0;
    let found = elements_of_solids(w)?;
    let cutters: Vec<_> = if w.ids("IFCGROUP").is_empty() {
        Vec::new()
    } else {
        crate::draw::cutters_read::read_cutters(w)?.into_iter().filter(|c| !c.of_solid.is_empty()).collect()
    };
    if found.is_empty() && cutters.is_empty() {
        return Ok(0);
    }
    let mut list = read_solids(w, false)?;
    for s in &mut list {
        if s.rec.limit.is_none() || !s.limit_state.is_empty() {
            continue;
        }
        let mm = measure_limit(w, &s.frame, &s.rec)?;
        let mut next = s.rec.clone();
        mm.apply(&mut next);
        if !mm.state.is_empty() || signature(&next) == signature(&s.rec) {
            continue;
        }
        let Ok(rec) = clean_recipe(&spec_of(&next)) else { continue }; // a taper that cannot reach that far: the last depth stays
        write_body(w, s.id, &rec)?;
        write_props(w, s.id, &rec)?;
        s.rec = rec;
        changed += 1;
    }
    let by_guid: HashMap<&str, &Solid> = list.iter().map(|s| (s.guid.as_str(), s)).collect();
    let mut had: HashSet<String> = HashSet::new();
    let mut drop: Vec<String> = Vec::new();
    for c in &cutters {
        if by_guid.get(c.of_solid.as_str()).is_some_and(|s| s.rec.cut) && !had.contains(&c.of_solid) {
            had.insert(c.of_solid.clone());
        } else {
            drop.push(c.guid.clone());
        }
    }
    if !drop.is_empty() {
        cg::remove_cutters(w, &drop)?;
    }
    for s in &list {
        if s.rec.cut && !had.contains(&s.guid) && !s.storey.is_empty() {
            cg::add_cutter(
                w,
                &CutterSpec {
                    shape: Some("solid".into()),
                    width: f64::NAN,
                    depth: f64::NAN,
                    height: f64::NAN,
                    diameter: f64::NAN,
                    source: s.guid.clone(),
                    of_solid: s.guid.clone(),
                    storey: s.storey.clone(),
                    mode: Some("cut".into()),
                    name: Some(s.name.clone()),
                    ..CutterSpec::default()
                },
            )?;
        }
    }
    Ok(changed)
}

/// One element that takes the hatched cut of a section (`{ key, guid, kind, material }`).
#[derive(Clone, Debug, PartialEq)]
pub struct TrimItem {
    pub key: f64,
    pub guid: String,
    pub kind: &'static str,
    pub material: String,
}
/// The `addTrimSource` callback of solids-model.js: a solid with a material is hatched where a section cuts it, like a drawn-profile beam.
pub fn trim_source(w: &mut W<'_>, key_base: f64) -> R<Vec<TrimItem>> {
    let names: HashMap<String, String> = read_materials(w, &[])
        .map_err(mat_err)?
        .iter()
        .filter_map(|m| Some((m.get("id")?.as_str()?.to_string(), m.get("name").and_then(J::as_str).unwrap_or("").to_string())))
        .collect();
    Ok(read_solids(w, true)?
        .into_iter()
        .filter(|s| !s.rec.cut && !s.rec.material.is_empty())
        .map(|s| TrimItem {
            key: key_base + s.id,
            guid: s.guid.clone(),
            kind: "solid",
            material: names.get(&s.rec.material).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| s.rec.material.clone()),
        })
        .collect())
}
