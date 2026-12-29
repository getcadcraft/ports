//! planting-model.js (BimCraft 0.17.0, MW.368) — Tree and Planting as elements of the open model: one tree (an
//! IfcGeographicElement ObjectType "Tree" whose body is a mapped item of a shared IfcGeographicElementType, one per crown shape
//! and size) and a Planting (an IfcGeographicElement ObjectType "Planting" with a foot print, that owns its trees). The numbers
//! of a tree are `tree_mesh`, the layout is `arch_planting`; this file is the model side (millimetres, world axes).
//!
//! Every op is the body of the JavaScript's `op(fn)`: run it inside `W::run` and it returns what the JavaScript's closure
//! returns as JSON (`{ id, ids, made: {}, count }`; a `Map` is `{}` in JSON).
//!
//! Where it differs: the JavaScript asks `tin.js` for the ground only when it is loaded, and 0.17's `finishedSurface` clips the
//! ground to the terrain's boundary; the Rust terrain reader (`draw::resterrain`) has no boundary, so a tree on a terrain whose
//! boundary clips it is set on the unclipped grade. `treesOnGround` is not hooked into a ground-follower list (`addGroundFollower`
//! has no list in Rust): a caller that changes the ground calls [`trees_on_ground`] where `res-terrain.js` runs the ground followers. No oracle for it: `tin.js` needs the `delaunator` package, which is not installed for this slice.

use cc_io_ifc::model::Id;
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::arch_planting::{AreaOpts, LineOpts, Mix, Pinned, plant_area, plant_line};
use crate::draw::levels::read_levels;
use crate::draw::resterrain::{finished_surface, read_hardscape, read_terrain, site_map, site_of, smap};
use crate::draw::rooms::plan_loops;
use crate::draw::tr::{t, t0};
use crate::draw::wall_model::read_model_walls;
use crate::draw::wall_outlines::{WallSpec, wall_outlines};
use crate::draw::writer::{W, inv4j, key_err, round_d, row};
use crate::js::{locale_cmp, num_str, round, str_num};
use crate::jsv::{jnum, num as js_num};
use crate::load_takedown_read::js_stringify;
use crate::tree_mesh::{Spec, tree_key, tree_mesh, tree_spec};
use crate::util::apply4;
use crate::wapi::{JV, P};
use cc_civil::tin::Surface;

pub const TREE_PSET: &str = "CadCraft_Tree";
pub const PLANTING_PSET: &str = "CadCraft_Planting";
pub const PLANTS_MAX: usize = 5000;
pub const MIX_MAX: usize = 12;
const COLOUR_TRUNK: [f64; 3] = [0.42, 0.3, 0.2];
const COLOUR_LEAF: [f64; 3] = [0.3, 0.55, 0.26];
const COLOUR_BARE: [f64; 3] = [0.45, 0.36, 0.27];

/// `MIX_DEFAULT`
pub fn mix_default() -> J {
    json!([
        {"key": "tree", "kind": "tree", "share": 70, "minWidth": 3000, "maxWidth": 4000},
        {"key": "shrub", "kind": "shrub", "share": 30, "minWidth": 1000, "maxWidth": 1600},
    ])
}
/// `PLANTING_DEFAULTS` (keys in the JavaScript's order).
pub fn planting_defaults() -> Map<String, J> {
    let mut m = Map::new();
    for (k, v) in [
        ("spacing", json!(4000)),
        ("count", json!(0)),
        ("regularity", json!(0.4)),
        ("sizeVar", json!(0.3)),
        ("seed", json!(1)),
        ("margin", json!(500)),
        ("offset", json!(0)),
        ("mix", mix_default()),
    ] {
        m.insert(k.to_string(), v);
    }
    m
}

fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0
}
/// `num(v, d)`: `Number(v)` when finite, else `d`.
fn numd(v: Option<&J>, d: f64) -> f64 {
    let x = js_num(v);
    if x.is_finite() { x } else { d }
}
fn type_err() -> JsErr {
    JsErr("TypeError".into())
}
fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}

// ---- the numbers of one plant → a tree spec (metres) ----

/// `specOfPlant(p)`: a plant of the layout (width, height in m) as a tree spec: sizes on a 0.25 m grid (0.1 m for shrubs) so trees of
/// one kind share a mesh; the crown is rounded DOWN, never wider than the clear radius it was placed with.
pub fn spec_of_plant(kind: &str, width: f64, height: f64, shape: Option<&str>, leaf: Option<bool>) -> Spec {
    let shrub = kind == "shrub";
    let step = if shrub { 0.1 } else { 0.25 };
    let crown = cc_io_ifc::jsmath::max(step, r3((width / step + 1e-9).floor() * step));
    let height = cc_io_ifc::jsmath::max(step, r3(round(height / step) * step));
    let mut o =
        json!({"height": height, "crown": crown, "shape": shape.filter(|s| !s.is_empty()).unwrap_or("round"), "leaf": leaf != Some(false)});
    if shrub && let Some(m) = o.as_object_mut() {
        m.insert("trunkClear".into(), json!(cc_io_ifc::jsmath::min(0.2, height * 0.1)));
        m.insert("trunkDia".into(), json!(0.03));
    }
    spec_of(&o)
}
fn spec_of(o: &J) -> Spec {
    tree_spec(Some(o)).unwrap_or(Spec { height: 8.0, crown: 5.0, shape: "round".into(), trunk_clear: 2.4, trunk_dia: 0.24, leaf: true })
}

/// `packSpec(s)`
pub fn pack_spec(s: &Spec) -> String {
    [
        s.shape.clone(),
        num_str(s.height),
        num_str(s.crown),
        num_str(s.trunk_clear),
        num_str(s.trunk_dia),
        (if s.leaf { "1" } else { "0" }).into(),
    ]
    .join("|")
}
/// `unpackSpec(text)`
pub fn unpack_spec(text: &P) -> Spec {
    let s = if text.truthy() { text.string() } else { String::new() };
    let parts: Vec<&str> = s.split('|').collect();
    let at = |i: usize| parts.get(i).copied();
    let num_or_nan = |i: usize| match at(i) {
        Some(x) => {
            let v = str_num(x);
            if v.is_finite() { json!(v) } else { json!("NaN") }
        }
        None => json!("NaN"),
    };
    let mut o = Map::new();
    o.insert("shape".into(), at(0).map_or(J::Null, |x| json!(x)));
    for (k, i) in [("height", 1), ("crown", 2), ("trunkClear", 3), ("trunkDia", 4)] {
        o.insert(k.into(), num_or_nan(i));
    }
    o.insert("leaf".into(), json!(at(5) != Some("0")));
    spec_of(&J::Object(o))
}

// ---- reading ----

/// One tree of the model.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub id: Id,
    pub guid: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub spec: Spec,
    pub seed: f64,
    pub species: String,
    pub species_name: String,
    pub kind: String,
    pub planting: String,
    pub pinned: bool,
}
impl Tree {
    pub fn json(&self) -> J {
        json!({"id": self.id, "guid": self.guid, "name": self.name, "x": self.x, "y": self.y, "z": self.z,
               "spec": {"height": self.spec.height, "crown": self.spec.crown, "shape": self.spec.shape, "trunkClear": self.spec.trunk_clear, "trunkDia": self.spec.trunk_dia, "leaf": self.spec.leaf},
               "seed": self.seed, "species": self.species, "speciesName": self.species_name, "kind": self.kind, "planting": self.planting, "pinned": self.pinned})
    }
}

fn text_or(p: Option<&P>, d: &str) -> String {
    match p {
        Some(v) if v.truthy() => v.string(),
        _ => d.to_string(),
    }
}

/// `readTrees(w)`
pub fn read_trees(w: &mut W<'_>) -> R<Vec<Tree>> {
    let mut out = Vec::new();
    for id in w.ids("IFCGEOGRAPHICELEMENT") {
        let Some(ps) = w.read_pset(id, TREE_PSET)? else { continue };
        let l = w.must(id)?;
        let Some(lp) = l.a("ObjectPlacement").href() else { continue };
        let m = w.api.world(lp)?;
        let (x, y, z) = (m[12] * w.unit_mm, m[13] * w.unit_mm, m[14] * w.unit_mm);
        let seed = ps.get("Seed").map_or(0.0, P::number);
        let pinned = match ps.get("Pinned") {
            Some(P::Bool(true)) => true,
            Some(P::Num(n)) => *n == 1.0,
            Some(P::Str(s)) => s.lossy() == "true",
            _ => false,
        };
        out.push(Tree {
            id,
            guid: l.a("GlobalId").val_str().unwrap_or_default(),
            name: l.a("Name").text_or_empty(),
            x,
            y,
            z,
            spec: unpack_spec(ps.get("Spec").unwrap_or(&P::Undef)),
            seed: if seed.is_nan() { 0.0 } else { seed },
            species: text_or(ps.get("Species"), "tree"),
            species_name: text_or(ps.get("SpeciesName"), ""),
            kind: if ps.get("Kind").and_then(P::as_str).as_deref() == Some("shrub") { "shrub".into() } else { "tree".into() },
            planting: text_or(ps.get("Planting"), ""),
            pinned,
        });
    }
    Ok(out)
}

/// One Planting of the model: its record (the JSON of `CadCraft_Planting.Record`) and the tree count it kept.
#[derive(Clone, Debug, PartialEq)]
pub struct PlantingRec {
    pub id: Id,
    pub guid: String,
    pub name: String,
    pub rec: J,
    pub count: f64,
}

/// `readPlantings(w)`
pub fn read_plantings(w: &mut W<'_>) -> R<Vec<PlantingRec>> {
    let mut out = Vec::new();
    for id in w.ids("IFCGEOGRAPHICELEMENT") {
        let Some(ps) = w.read_pset(id, PLANTING_PSET)? else { continue };
        let Some(rec_p) = ps.get("Record").filter(|p| p.truthy()) else { continue };
        let Ok(rec) = serde_json::from_str::<J>(&rec_p.string()) else { continue };
        let l = w.must(id)?;
        let count = ps.get("Count").map_or(0.0, P::number);
        out.push(PlantingRec {
            id,
            guid: l.a("GlobalId").val_str().unwrap_or_default(),
            name: l.a("Name").text_or_empty(),
            rec,
            count: if count.is_nan() { 0.0 } else { count },
        });
    }
    Ok(out)
}

/// One row of the plant list.
#[derive(Clone, Debug, PartialEq)]
pub struct PlantRow {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub count: usize,
    pub planted: usize,
    pub single: usize,
}
/// `plantList(w, trees)`: the model's trees counted by species, by name; and the total.
pub fn plant_list(trees: &[Tree]) -> (Vec<PlantRow>, usize) {
    let mut rows: Vec<PlantRow> = Vec::new();
    for t in trees {
        let i = match rows.iter().position(|r| r.key == t.species) {
            Some(i) => i,
            None => {
                rows.push(PlantRow {
                    key: t.species.clone(),
                    name: t.species_name.clone(),
                    kind: t.kind.clone(),
                    count: 0,
                    planted: 0,
                    single: 0,
                });
                rows.len() - 1
            }
        };
        if let Some(r) = rows.get_mut(i) {
            r.count += 1;
            if t.planting.is_empty() {
                r.single += 1;
            } else {
                r.planted += 1;
            }
        }
    }
    let by = |r: &PlantRow| if r.name.is_empty() { r.key.clone() } else { r.name.clone() };
    rows.sort_by(|a, b| locale_cmp(&by(a), &by(b)));
    (rows, trees.len())
}
/// `plantListRows(list, label)`: the list as a table's rows (text).
pub fn plant_list_rows(rows: &[PlantRow], label: &dyn Fn(&PlantRow) -> String) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| {
            vec![
                if r.name.is_empty() { label(r) } else { r.name.clone() },
                r.key.clone(),
                r.count.to_string(),
                r.planted.to_string(),
                r.single.to_string(),
            ]
        })
        .collect()
}

/// `levelZ(w)`: the elevation of the level at the ground (within 1 mm of 0), else the first level's.
pub fn level_z(w: &mut W<'_>) -> R<f64> {
    let l = read_levels(w)?;
    Ok(l.iter().find(|x| x.elevation.abs() < 1.0).or_else(|| l.first()).map_or(0.0, |g| g.elevation))
}

/// `groundOf(w)`: the finished ground or None.
fn ground_of(w: &mut W<'_>) -> Option<Surface> {
    match read_terrain(w) {
        Ok(Some(trn)) => finished_surface(w, &trn).ok().flatten(),
        _ => None,
    }
}
/// `zOn(fin, base, x, y)`
fn z_on(fin: Option<&Surface>, base: f64, x: f64, y: f64) -> f64 {
    match fin.and_then(|f| f.z_at(x, y)) {
        Some(z) if z.is_finite() => z,
        _ => base,
    }
}

/// `keepOuts(w)`: what a plant must keep out of, as polygons in world mm: the buildings' outlines (closed wall loops) and the paving.
pub fn keep_outs(w: &mut W<'_>) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let walls_part = |w: &mut W<'_>, out: &mut Vec<Vec<[f64; 2]>>| -> R<()> {
        for lv in read_levels(w)? {
            let walls = read_model_walls(w, Some(lv.id))?;
            if walls.is_empty() {
                continue;
            }
            let specs: Vec<WallSpec> = walls.iter().map(|x| x.spec()).collect();
            let polys: Vec<Vec<[f64; 2]>> =
                wall_outlines(&specs, 1.0, None).iter().filter_map(|(_, o)| o.as_ref().map(|o| o.poly.clone())).collect();
            let l = plan_loops(&polys);
            let m = w.storey_world(lv.id)?;
            for o in &l.outlines {
                out.push(
                    o.poly
                        .iter()
                        .map(|p| {
                            let q = apply4(&m, p[0], p[1], 0.0);
                            [q[0], q[1]]
                        })
                        .collect(),
                );
            }
        }
        Ok(())
    };
    let _ = walls_part(w, &mut out); // no walls to keep out of
    if let Ok(hs) = read_hardscape(w) {
        for h in hs {
            if h.points.len() >= 3 {
                out.push(h.points.iter().map(|p| [p[0], p[1]]).collect());
            }
        }
    }
    out
}

// ---- layout of a Planting ----

/// The cleaned record of a Planting (`cleanRec`): the JSON object as the JavaScript holds it (keys in its order) and its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub json: Map<String, J>,
    pub mode: String,
    pub points: Vec<[f64; 2]>,
    pub mix: Vec<MixRec>,
    pub spacing: f64,
    pub count: f64,
    pub regularity: f64,
    pub size_var: f64,
    pub seed: f64,
    pub margin: f64,
    pub offset: f64,
}
/// One species of the mix after cleaning.
#[derive(Clone, Debug, PartialEq)]
pub struct MixRec {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub share: f64,
    pub min_width: f64,
    pub max_width: f64,
    pub height: f64,
    pub shape: String,
    pub leaf: bool,
}

/// `p[i]` of a value (arrays, strings and objects have one; a number or boolean has none; null and undefined throw).
fn index_of(p: &J, i: usize) -> Result<Option<J>, JsErr> {
    match p {
        J::Null => Err(type_err()),
        J::Array(a) => Ok(a.get(i).cloned()),
        J::String(s) => Ok(s.encode_utf16().nth(i).map(|u| json!(String::from_utf16_lossy(&[u])))),
        J::Object(o) => Ok(o.get(&i.to_string()).cloned()),
        _ => Ok(None),
    }
}
fn js_truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) | Some(J::Bool(false)) => false,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `cleanRec(rec)`: the record checked and its numbers fixed; the keys it was given stay, in their order. Err: a TypeError the
/// JavaScript would throw, or the key of a `fail`.
pub fn clean_rec(rec_in: &Map<String, J>) -> Result<Rec, JsErr> {
    let mut r = planting_defaults();
    for (k, v) in rec_in {
        r.insert(k.clone(), v.clone());
    }
    let mode = if r.get("mode").and_then(J::as_str) == Some("line") { "line" } else { "area" };
    r.insert("mode".into(), json!(mode));
    let pts_in: Vec<J> = match r.get("points") {
        Some(J::Array(a)) => a.clone(),
        v if !js_truthy(v) => vec![],
        _ => return Err(type_err()),
    };
    let mut points: Vec<[f64; 2]> = Vec::new();
    for p in &pts_in {
        let a = index_of(p, 0)?;
        let b = index_of(p, 1)?;
        points.push([round_d(js_num(a.as_ref()), 1), round_d(js_num(b.as_ref()), 1)]);
    }
    r.insert("points".into(), J::Array(points.iter().map(|p| json!([jnum(p[0]), jnum(p[1])])).collect()));
    if points.len() < if mode == "line" { 2 } else { 3 } || points.iter().any(|p| !p.iter().all(|v| v.is_finite())) {
        return Err(key_err(if mode == "line" { "trp.err.line" } else { "trp.err.area" }));
    }
    let mix_src: Vec<J> = match r.get("mix") {
        Some(J::Array(a)) if !a.is_empty() => a.clone(),
        _ => mix_default().as_array().cloned().unwrap_or_default(),
    };
    let mut mix: Vec<MixRec> = Vec::new();
    for m in mix_src.iter().take(MIX_MAX) {
        if m.is_null() {
            return Err(type_err());
        }
        let g = |k: &str| m.get(k);
        let s = |v: Option<&J>| crate::load_takedown_read::js_string(v.unwrap_or(&J::Null));
        let key_v = if js_truthy(g("key")) {
            g("key")
        } else if js_truthy(g("kind")) {
            g("kind")
        } else {
            None
        };
        let min_w = cc_io_ifc::jsmath::max(200.0, numd(g("minWidth"), 3000.0));
        let h = js_num(g("height"));
        mix.push(MixRec {
            key: key_v.map_or_else(|| "tree".to_string(), |v| s(Some(v))),
            name: if js_truthy(g("name")) { s(g("name")) } else { String::new() },
            kind: if g("kind").and_then(J::as_str) == Some("shrub") { "shrub".into() } else { "tree".into() },
            share: cc_io_ifc::jsmath::max(0.0, numd(g("share"), 0.0)),
            min_width: min_w,
            max_width: cc_io_ifc::jsmath::max(200.0, numd(g("maxWidth"), numd(g("minWidth"), 3000.0))),
            height: if h > 0.0 { numd(g("height"), 0.0) } else { 0.0 },
            shape: if js_truthy(g("shape")) { s(g("shape")) } else { String::new() },
            leaf: g("leaf") != Some(&J::Bool(false)),
        });
    }
    if !mix.iter().any(|m| m.share > 0.0) {
        return Err(key_err("trp.err.mix"));
    }
    for m in &mut mix {
        if m.max_width < m.min_width {
            m.max_width = m.min_width;
        }
    }
    r.insert(
        "mix".into(),
        J::Array(
            mix.iter()
                .map(|m| json!({"key": m.key, "name": m.name, "kind": m.kind, "share": jnum(m.share), "minWidth": jnum(m.min_width), "maxWidth": jnum(m.max_width), "height": jnum(m.height), "shape": m.shape, "leaf": m.leaf}))
                .collect(),
        ),
    );
    let spacing = cc_io_ifc::jsmath::max(300.0, numd(r.get("spacing"), 4000.0));
    let count = cc_io_ifc::jsmath::max(0.0, numd(r.get("count"), 0.0).floor());
    let regularity = cc_io_ifc::jsmath::min(1.0, cc_io_ifc::jsmath::max(0.0, numd(r.get("regularity"), 0.4)));
    let size_var = cc_io_ifc::jsmath::min(1.0, cc_io_ifc::jsmath::max(0.0, numd(r.get("sizeVar"), 0.3)));
    let seed = numd(r.get("seed"), 1.0).floor();
    let margin = cc_io_ifc::jsmath::max(0.0, numd(r.get("margin"), 500.0));
    let offset = numd(r.get("offset"), 0.0);
    for (k, v) in [
        ("spacing", spacing),
        ("count", count),
        ("regularity", regularity),
        ("sizeVar", size_var),
        ("seed", seed),
        ("margin", margin),
        ("offset", offset),
    ] {
        r.insert(k.into(), jnum(v));
    }
    Ok(Rec { json: r, mode: mode.into(), points, mix, spacing, count, regularity, size_var, seed, margin, offset })
}

/// One plant the layout placed, in world mm.
#[derive(Clone, Debug)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub plant: crate::arch_planting::Plant,
}
/// The layout of a Planting.
pub struct PlantingLayout {
    pub rec: Rec,
    pub skipped: usize,
    pub plants: Vec<Placed>,
}

/// `layout(w, rec, { pinned, keepOut, fin })`: the plants of a record, not counting the pinned, and how many darts found no room.
pub fn layout(
    w: &mut W<'_>,
    rec_in: &Map<String, J>,
    pinned: &[Tree],
    keep_out: Option<Vec<Vec<[f64; 2]>>>,
    fin: Option<Option<Surface>>,
) -> R<PlantingLayout> {
    let rec = clean_rec(rec_in)?;
    let k = 1.0 / 1000.0;
    let ko = match keep_out {
        Some(v) => v,
        None => keep_outs(w),
    };
    let g = match fin {
        Some(f) => f,
        None => ground_of(w),
    };
    let base = level_z(w)?;
    let ground = |x: f64, y: f64| z_on(g.as_ref(), base, x * 1000.0, y * 1000.0) * k;
    let mix: Vec<Mix> = rec
        .mix
        .iter()
        .map(|m| Mix {
            key: m.key.clone(),
            kind: Some(m.kind.clone()),
            share: Some(m.share),
            min_width: Some(m.min_width * k),
            max_width: Some(m.max_width * k),
            height: (m.height > 0.0).then_some(m.height * k),
            shape: (!m.shape.is_empty()).then(|| m.shape.clone()),
            leaf: (!m.leaf).then_some(false),
            name: Some(m.name.clone()),
        })
        .collect();
    let pin: Vec<Pinned> = pinned
        .iter()
        .map(|t| Pinned {
            x: t.x * k,
            y: t.y * k,
            z: Some(t.z * k),
            key: t.species.clone(),
            width: Some(t.spec.crown),
            height: Some(t.spec.height),
            kind: Some(t.kind.clone()),
        })
        .collect();
    let keep: Vec<Vec<[f64; 2]>> = ko.iter().map(|p| p.iter().map(|q| [q[0] * k, q[1] * k]).collect()).collect();
    let pts: Vec<[f64; 2]> = rec.points.iter().map(|p| [p[0] * k, p[1] * k]).collect();
    let (count, spacing) = if rec.count != 0.0 { (Some(rec.count), None) } else { (None, Some(rec.spacing * k)) };
    let lay = if rec.mode == "line" {
        plant_line(&LineOpts {
            line: pts,
            mix,
            spacing,
            count,
            regularity: Some(rec.regularity),
            size_var: Some(rec.size_var),
            seed: Some(rec.seed),
            keep_out: keep,
            margin: Some(rec.margin * k),
            ground: Some(&ground),
            pinned: pin,
            offset: Some(rec.offset * k),
            offset_var: None,
        })
    } else {
        plant_area(&AreaOpts {
            area: pts,
            mix,
            spacing,
            count,
            regularity: Some(rec.regularity),
            size_var: Some(rec.size_var),
            seed: Some(rec.seed),
            keep_out: keep,
            margin: Some(rec.margin * k),
            ground: Some(&ground),
            pinned: pin,
        })
    };
    let plants: Vec<Placed> = lay
        .plants
        .into_iter()
        .filter(|p| !p.pinned)
        .take(PLANTS_MAX)
        .map(|p| Placed { x: p.x * 1000.0, y: p.y * 1000.0, z: p.z * 1000.0, plant: p })
        .collect();
    Ok(PlantingLayout { rec, skipped: lay.skipped, plants })
}

/// `speciesRows(plants)`: "key:n; key:n" by key.
fn species_rows(keys: &[String]) -> String {
    let mut c: Vec<(String, usize)> = Vec::new();
    for k in keys {
        match c.iter_mut().find(|(x, _)| x == k) {
            Some(e) => e.1 += 1,
            None => c.push((k.clone(), 1)),
        }
    }
    c.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    c.iter().map(|(k, n)| format!("{k}:{n}")).collect::<Vec<_>>().join("; ")
}

// ---- where things stand ----

/// `frameOf(w)`: the frame trees are written in: the site's axes (as the terrain), else the first level's.
struct Frame {
    container: Id,
    lp: Option<Id>,
    local: Option<[f64; 16]>,
}
impl Frame {
    fn map(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        smap(self.local.as_ref(), x, y, z)
    }
}
fn frame_of(w: &mut W<'_>) -> R<Frame> {
    if let Some(site) = site_of(w) {
        let lp = w.must(site)?.a("ObjectPlacement").href();
        return Ok(Frame { container: site, lp, local: site_map(w)? });
    }
    let Some(st) = w.ids("IFCBUILDINGSTOREY").first().copied() else { return Err(key_err("model.err.nolevel")) };
    let mi = inv4j(&w.storey_world(st)?)?;
    let lp = w.must(st)?.a("ObjectPlacement").href();
    Ok(Frame { container: st, lp, local: Some(mi) })
}

// ---- the shared tree mesh: one type per spec ----

struct TypeRec {
    id: Id,
    map: Id,
    key: String,
    rel: Vec<Id>,
}
#[derive(Default)]
struct Ctx {
    types: Vec<TypeRec>,
    scanned: bool,
}
impl Ctx {
    fn find(&self, key: &str) -> Option<usize> {
        self.types.iter().position(|t| t.key == key)
    }
}

fn tree_type(w: &mut W<'_>, spec: &Spec, seed: f64, c: &mut Ctx) -> R<usize> {
    let key = tree_key(spec, seed);
    if let Some(i) = c.find(&key) {
        return Ok(i);
    }
    if !c.scanned {
        c.scanned = true;
        for id in w.ids("IFCGEOGRAPHICELEMENTTYPE") {
            let l = w.must(id)?;
            let tag = l.a("Tag").val();
            let map = match l.a("RepresentationMaps") {
                JV::L(v) => v.first().and_then(JV::href),
                _ => None,
            };
            if let (true, Some(map)) = (tag.truthy(), map) {
                let tag = tag.string();
                if c.find(&tag).is_none() {
                    c.types.push(TypeRec { id, map, key: tag, rel: vec![] });
                }
            }
        }
        if let Some(i) = c.find(&key) {
            return Ok(i);
        }
    }
    let m = tree_mesh(spec, seed);
    let n = m.pos.len() / 3;
    let mut coords: Vec<JV> = Vec::with_capacity(n);
    for i in 0..n {
        let v = |k: usize| JV::Num(round_d(w.u(f64::from(m.pos.get(i * 3 + k).copied().unwrap_or(0.0)) * 1000.0), 3));
        coords.push(JV::L(vec![v(0), v(1), v(2)]));
    }
    let list = if w.x3 {
        w.make("IFCCARTESIANPOINTLIST3D", vec![JV::L(coords), JV::Null])?
    } else {
        w.make("IFCCARTESIANPOINTLIST3D", vec![JV::L(coords)])?
    };
    let tri: Vec<Vec<u32>> = m.idx.chunks(3).map(<[u32]>::to_vec).collect();
    let mut set = |w: &mut W<'_>, a: usize, b: usize| -> R<Id> {
        let rows: Vec<JV> = tri
            .get(a..b)
            .unwrap_or(&[])
            .iter()
            .map(|t3| JV::L(t3.iter().map(|&i| w.t("IFCPOSITIVEINTEGER", P::Num(f64::from(i) + 1.0))).collect()))
            .collect();
        let closed = w.t("IFCBOOLEAN", P::Bool(false));
        w.make("IFCTRIANGULATEDFACESET", vec![JV::H(list), JV::Null, closed, JV::L(rows), JV::Null])
    };
    let trunk = set(w, 0, m.trunk_tris)?;
    let crown = set(w, m.trunk_tris, tri.len())?;
    let s1 = w.surface_style(&t0("trp.style.trunk"), COLOUR_TRUNK, 0.0)?;
    w.style_item(trunk, s1)?;
    let s2 = w.surface_style(
        &t0(if spec.leaf { "trp.style.leaf" } else { "trp.style.bare" }),
        if spec.leaf { COLOUR_LEAF } else { COLOUR_BARE },
        0.0,
    )?;
    w.style_item(crown, s2)?;
    let rep = w.rep("body", "Body", "Tessellation", &[trunk, crown])?;
    let org = w.origin()?;
    let map = w.make("IFCREPRESENTATIONMAP", vec![JV::H(org), JV::H(rep)])?;
    let name = t(
        "trp.type.name",
        &[("shape", &t0(&format!("trp.shape.{}", spec.shape))), ("h", &num_str(r3(spec.height))), ("c", &num_str(r3(spec.crown)))],
    );
    let g = w.guid();
    let oh = w.owner_history();
    let nm = w.l(&name);
    let tag = w.l(&key);
    let et = w.l("Tree");
    let id = w.make(
        "IFCGEOGRAPHICELEMENTTYPE",
        vec![g, oh, nm, JV::Null, JV::Null, JV::L(vec![]), JV::L(vec![JV::H(map)]), tag, et, JV::e("USERDEFINED")],
    )?;
    c.types.push(TypeRec { id, map, key, rel: vec![] });
    Ok(c.types.len() - 1)
}

/// After a batch: each type gets ONE relation to the occurrences made in it, and the container ONE relation to all of them.
fn finish_batch(w: &mut W<'_>, c: &mut Ctx, f: &Frame, made: &[Id]) -> R<()> {
    for ty in &mut c.types {
        if !ty.rel.is_empty() {
            let g = w.guid();
            let oh = w.owner_history();
            w.make(
                "IFCRELDEFINESBYTYPE",
                vec![g, oh, JV::Null, JV::Null, JV::L(ty.rel.iter().map(|i| JV::H(*i)).collect()), JV::H(ty.id)],
            )?;
            ty.rel.clear();
        }
    }
    if !made.is_empty() {
        let g = w.guid();
        let oh = w.owner_history();
        w.make(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE",
            vec![g, oh, JV::Null, JV::Null, JV::L(made.iter().map(|i| JV::H(*i)).collect()), JV::H(f.container)],
        )?;
    }
    Ok(())
}

/// What `writeTree` is given: `{ x, y, z, spec, seed, species, speciesName, kind, name, planting, pinned, guid }`.
struct NewTree {
    x: f64,
    y: f64,
    z: f64,
    spec: Spec,
    seed: f64,
    species: String,
    species_name: String,
    kind: String,
    name: String,
    planting: String,
    pinned: bool,
    guid: Option<String>,
}

/// `packRows(t, spec)`
fn pack_rows(t: &NewTree, spec: &Spec) -> Vec<crate::draw::writer::Row> {
    let seed = if t.seed.is_nan() { 0.0 } else { t.seed };
    vec![
        row("Spec", "IFCTEXT", P::s(&pack_spec(spec))),
        row(
            "Species",
            "IFCLABEL",
            P::s(if !t.species.is_empty() {
                &t.species
            } else if !t.kind.is_empty() {
                &t.kind
            } else {
                "tree"
            }),
        ),
        row("SpeciesName", "IFCLABEL", P::s(&t.species_name)),
        row("Kind", "IFCLABEL", P::s(if t.kind == "shrub" { "shrub" } else { "tree" })),
        row("Seed", "IFCINTEGER", P::Num(round(seed))),
        row("Planting", "IFCLABEL", P::s(&t.planting)),
        row("Pinned", "IFCBOOLEAN", P::Bool(t.pinned)),
    ]
}

/// One tree into the open writer → its id.
fn write_tree(w: &mut W<'_>, t: &NewTree, f: &Frame, c: &mut Ctx, made: &mut Vec<Id>) -> R<Id> {
    let spec = recheck(&t.spec);
    let ti = tree_type(w, &spec, if t.seed.is_nan() { 0.0 } else { t.seed }, c)?;
    let guid = w.gid(t.guid.as_deref());
    let [lx, ly, lz] = f.map(t.x, t.y, t.z);
    let place = w.place_at(f.lp, round_d(lx, 3), round_d(ly, 3), round_d(lz, 3), 0.0)?;
    let tmap = c.types.get(ti).map(|x| x.map).ok_or_else(type_err)?;
    let op = w.operator()?;
    let mi = w.make("IFCMAPPEDITEM", vec![JV::H(tmap), JV::H(op)])?;
    let ctx = w.ctx_of("body")?;
    let (l1, l2) = (w.l("Body"), w.l("MappedRepresentation"));
    let rep = w.make("IFCSHAPEREPRESENTATION", vec![JV::H(ctx), l1, l2, JV::L(vec![JV::H(mi)])])?;
    let pds = w.make("IFCPRODUCTDEFINITIONSHAPE", vec![JV::Null, JV::Null, JV::L(vec![JV::H(rep)])])?;
    let nm = if !t.name.is_empty() {
        t.name.clone()
    } else if !t.species_name.is_empty() {
        t.species_name.clone()
    } else {
        t0(if t.kind == "shrub" { "trp.kind.shrub" } else { "trp.name" })
    };
    let gj = w.gid_jv(&guid);
    let oh = w.owner_history();
    let (njv, ot) = (w.l(&nm), w.l("Tree"));
    let id = w.make("IFCGEOGRAPHICELEMENT", vec![gj, oh, njv, JV::Null, ot, JV::H(place), JV::H(pds), JV::Null, JV::s("USERDEFINED")])?;
    w.note_guid(&guid, id);
    w.upsert_pset(id, TREE_PSET, &pack_rows(t, &spec))?;
    if let Some(x) = c.types.get_mut(ti) {
        x.rel.push(id);
    }
    made.push(id);
    Ok(id)
}
fn recheck(s: &Spec) -> Spec {
    crate::tree_mesh::recheck(s)
}

fn done(id: Id, ids: &[Id]) -> J {
    json!({"id": id, "ids": ids, "made": {}})
}

fn obj_of(v: &J) -> Map<String, J> {
    v.as_object().cloned().unwrap_or_default()
}
fn str_of(v: Option<&J>) -> String {
    crate::load_takedown_read::js_string(v.unwrap_or(&J::Null))
}

/// `placeTree(spec)`: ONE tree, standing on the finished ground (else on the ground level).
pub fn place_tree(w: &mut W<'_>, spec: &J) -> R<J> {
    let f = frame_of(w)?;
    let mut c = Ctx::default();
    let mut made: Vec<Id> = Vec::new();
    let kind = if spec.get("kind").and_then(J::as_str) == Some("shrub") { "shrub" } else { "tree" };
    let fin = ground_of(w);
    let x = numd(spec.get("x"), f64::NAN);
    let y = numd(spec.get("y"), f64::NAN);
    if !x.is_finite() || !y.is_finite() {
        return Err(key_err("trp.err.at"));
    }
    let zn = js_num(spec.get("z"));
    let z = if zn.is_finite() { zn } else { z_on(fin.as_ref(), level_z(w)?, x, y) };
    let src = if js_truthy(spec.get("spec")) { spec.get("spec") } else { Some(spec) };
    let ts = tree_spec(src)?;
    let truthy_or = |k: &str, d: &str| if js_truthy(spec.get(k)) { str_of(spec.get(k)) } else { d.to_string() };
    let seed = if js_truthy(spec.get("seed")) { js_num(spec.get("seed")) } else { 0.0 };
    let nt = NewTree {
        x,
        y,
        z,
        spec: ts,
        seed,
        species: truthy_or("species", kind),
        species_name: truthy_or("speciesName", ""),
        kind: kind.into(),
        name: truthy_or("name", ""),
        planting: String::new(),
        pinned: false,
        guid: spec.get("guid").filter(|g| js_truthy(Some(g))).map(|g| str_of(Some(g))),
    };
    let id = write_tree(w, &nt, &f, &mut c, &mut made)?;
    finish_batch(w, &mut c, &f, &made)?;
    Ok(done(id, &[id]))
}

fn write_planting_shape(w: &mut W<'_>, id: Id, rec: &Rec, f: &Frame) -> R<()> {
    let pts: Vec<[f64; 2]> = rec
        .points
        .iter()
        .map(|p| {
            let q = f.map(p[0], p[1], 0.0);
            [q[0], q[1]]
        })
        .collect();
    let pl = w.polyline2(&pts, rec.mode != "line")?;
    let cs = w.make("IFCGEOMETRICCURVESET", vec![JV::L(vec![JV::H(pl)])])?;
    let rep = w.rep("foot", "FootPrint", "GeometricCurveSet", &[cs])?;
    w.set_shape(id, &[rep])
}

/// The Planting's trees are written (the pinned ones stay): fills `made`, returns the layout and the new ids.
fn grow_trees(
    w: &mut W<'_>,
    pl_guid: &str,
    rec: &Map<String, J>,
    f: &Frame,
    c: &mut Ctx,
    made: &mut Vec<Id>,
    pinned: &[Tree],
) -> R<(PlantingLayout, Vec<Id>)> {
    let lay = layout(w, rec, pinned, None, None)?;
    let mut planted = Vec::new();
    for (i, p) in lay.plants.iter().enumerate() {
        let spec = spec_of_plant(&p.plant.kind, p.plant.width, p.plant.height, p.plant.shape.as_deref(), p.plant.leaf);
        let nt = NewTree {
            x: p.x,
            y: p.y,
            z: p.z,
            spec,
            seed: f64::from(to_i32(lay.rec.seed + i as f64)),
            species: p.plant.key.clone(),
            species_name: p.plant.name.clone().unwrap_or_default(),
            kind: p.plant.kind.clone(),
            planting: pl_guid.to_string(),
            pinned: false,
            guid: None,
            name: String::new(),
        };
        planted.push(write_tree(w, &nt, f, c, made)?);
    }
    Ok((lay, planted))
}

fn set_planting_rows(w: &mut W<'_>, id: Id, rec: &Rec, species: &[String]) -> R<()> {
    let record = js_stringify(&J::Object(rec.json.clone()));
    w.upsert_pset(
        id,
        PLANTING_PSET,
        &[
            row("Record", "IFCTEXT", P::s(&record)),
            row("Count", "IFCINTEGER", P::Num(species.len() as f64)),
            row("Species", "IFCTEXT", P::s(&species_rows(species))),
        ],
    )?;
    Ok(())
}

/// `placePlanting(spec)`: ONE IfcGeographicElement ObjectType "Planting" (a foot print of the area or the line) that owns its trees.
pub fn place_planting(w: &mut W<'_>, spec: &J) -> R<J> {
    let mut merged = planting_defaults();
    for (k, v) in obj_of(spec) {
        merged.insert(k, v);
    }
    match spec.get("mix") {
        Some(m) => {
            merged.insert("mix".into(), m.clone());
        }
        None => {
            merged.insert("mix".into(), J::Null);
        }
    }
    let rec = clean_rec(&merged)?;
    let f = frame_of(w)?;
    let mut c = Ctx::default();
    let mut made: Vec<Id> = Vec::new();
    let guid = w.gid(spec.get("guid").and_then(J::as_str));
    let gj = w.gid_jv(&guid);
    let oh = w.owner_history();
    let name = if js_truthy(spec.get("name")) { str_of(spec.get("name")) } else { t0("planting.name") };
    let nm = w.l(&name);
    let ot = w.l("Planting");
    let at = w.place_at(f.lp, 0.0, 0.0, 0.0, 0.0)?;
    let id = w.make("IFCGEOGRAPHICELEMENT", vec![gj, oh, nm, JV::Null, ot, JV::H(at), JV::Null, JV::Null, JV::s("USERDEFINED")])?;
    w.note_guid(&guid, id);
    w.contain(id, f.container)?;
    let (lay, planted) = grow_trees(w, &guid, &rec.json, &f, &mut c, &mut made, &[])?;
    if planted.is_empty() {
        return Err(key_err("trp.err.empty"));
    }
    finish_batch(w, &mut c, &f, &made)?;
    write_planting_shape(w, id, &lay.rec, &f)?;
    let keys: Vec<String> = lay.plants.iter().map(|p| p.plant.key.clone()).collect();
    set_planting_rows(w, id, &lay.rec, &keys)?;
    let mut ids = vec![id];
    ids.extend(&planted);
    let mut o = done(id, &ids);
    if let Some(m) = o.as_object_mut() {
        m.insert("count".into(), json!(planted.len()));
    }
    Ok(o)
}

fn gone() -> JsErr {
    key_err("model.err.gone")
}
fn has_text(ch: &J, k: &str) -> Option<String> {
    ch.get(k).and_then(J::as_str).map(|s| s.trim_matches(cc_cad::js::is_ws).to_string()).filter(|s| !s.is_empty())
}
fn rename(w: &mut W<'_>, id: Id, name: &str) -> R<()> {
    let mut l = w.touch(id)?;
    l.set("Name", w.l(name));
    w.write(&mut l)
}

/// `changePlanting(guid, changes)`: any of the numbers; the trees that are not pinned are made again, pinned ones stay.
pub fn change_planting(w: &mut W<'_>, guid: &str, ch: &J) -> R<J> {
    let pl = read_plantings(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(gone)?;
    let mut merged = obj_of(&pl.rec);
    for (k, v) in obj_of(ch) {
        merged.insert(k, v);
    }
    let rec = clean_rec(&merged)?;
    let mine: Vec<Tree> = read_trees(w)?.into_iter().filter(|t| t.planting == guid).collect();
    let pinned: Vec<Tree> = mine.iter().filter(|t| t.pinned).cloned().collect();
    let loose: Vec<Id> = mine.iter().filter(|t| !t.pinned).map(|t| t.id).collect();
    if !loose.is_empty() {
        w.drop_product(&loose)?;
    }
    let f = frame_of(w)?;
    let mut c = Ctx::default();
    let mut made: Vec<Id> = Vec::new();
    let (lay, planted) = grow_trees(w, &pl.guid, &rec.json, &f, &mut c, &mut made, &pinned)?;
    finish_batch(w, &mut c, &f, &made)?;
    if js_truthy(ch.get("points")) || js_truthy(ch.get("mode")) {
        write_planting_shape(w, pl.id, &lay.rec, &f)?;
    }
    if let Some(n) = has_text(ch, "name") {
        rename(w, pl.id, &n)?;
    }
    let mut keys: Vec<String> = pinned.iter().map(|t| t.species.clone()).collect();
    keys.extend(lay.plants.iter().map(|p| p.plant.key.clone()));
    set_planting_rows(w, pl.id, &lay.rec, &keys)?;
    let mut ids = vec![pl.id];
    ids.extend(&planted);
    let mut o = json!({"id": pl.id, "ids": ids});
    if let Some(m) = o.as_object_mut() {
        m.insert("count".into(), json!(planted.len() + pinned.len()));
    }
    Ok(o)
}

/// `releasePlanting(guid)`: the trees become single trees (pinned, owned by nothing); the Planting element goes.
pub fn release_planting(w: &mut W<'_>, guid: &str) -> R<J> {
    let pl = read_plantings(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(gone)?;
    let mine: Vec<Tree> = read_trees(w)?.into_iter().filter(|t| t.planting == guid).collect();
    for t in &mine {
        w.upsert_pset(t.id, TREE_PSET, &[row("Planting", "IFCLABEL", P::s("")), row("Pinned", "IFCBOOLEAN", P::Bool(true))])?;
    }
    w.drop_product(&[pl.id])?;
    Ok(json!({"id": mine.first().map(|t| t.id), "ids": mine.iter().map(|t| t.id).collect::<Vec<_>>()}))
}

/// `removePlantings(guids)`: the Planting and its trees.
pub fn remove_plantings(w: &mut W<'_>, guids: &[String]) -> R<J> {
    let list: Vec<PlantingRec> = read_plantings(w)?.into_iter().filter(|x| guids.contains(&x.guid)).collect();
    let trees: Vec<Tree> = read_trees(w)?.into_iter().filter(|t| list.iter().any(|p| p.guid == t.planting)).collect();
    if !list.is_empty() {
        let mut ids: Vec<Id> = list.iter().map(|x| x.id).collect();
        ids.extend(trees.iter().map(|t| t.id));
        w.drop_product(&ids)?;
    }
    Ok(json!({"id": J::Null, "ids": []}))
}

/// `removeTrees(guids)`
pub fn remove_trees(w: &mut W<'_>, guids: &[String]) -> R<J> {
    let list: Vec<Tree> = read_trees(w)?.into_iter().filter(|t| guids.contains(&t.guid)).collect();
    if !list.is_empty() {
        let ids: Vec<Id> = list.iter().map(|t| t.id).collect();
        w.drop_product(&ids)?;
    }
    // a Planting keeps counting what it owns: the count is read back from its trees
    for pl in read_plantings(w)? {
        let n = read_trees(w)?.iter().filter(|t| t.planting == pl.guid).count() as f64;
        if n != pl.count {
            w.upsert_pset(pl.id, PLANTING_PSET, &[row("Count", "IFCINTEGER", P::Num(n))])?;
        }
    }
    Ok(json!({"id": J::Null, "ids": []}))
}

fn set_place(w: &mut W<'_>, t: &Tree, x: f64, y: f64, z: f64) -> R<()> {
    let f = frame_of(w)?;
    let [lx, ly, lz] = f.map(x, y, z);
    let lp = w.must(t.id)?.a("ObjectPlacement").href().ok_or_else(type_err)?;
    w.move_placement(lp, round_d(lx, 3), round_d(ly, 3), round_d(lz, 3), 0.0)
}

/// `changeTree(guid, changes)`: a tree of a Planting that is moved or changed is PINNED.
pub fn change_tree(w: &mut W<'_>, guid: &str, ch: &J) -> R<J> {
    let t = read_trees(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(gone)?;
    let fin = ground_of(w);
    let base = level_z(w)?;
    let def = |k: &str| ch.get(k).is_some();
    let x = if def("x") { numd(ch.get("x"), t.x) } else { t.x };
    let y = if def("y") { numd(ch.get("y"), t.y) } else { t.y };
    let mut so = Map::new();
    so.insert("height".into(), json!(t.spec.height));
    so.insert("crown".into(), json!(t.spec.crown));
    so.insert("shape".into(), json!(t.spec.shape));
    so.insert("trunkClear".into(), json!(t.spec.trunk_clear));
    so.insert("trunkDia".into(), json!(t.spec.trunk_dia));
    so.insert("leaf".into(), json!(t.spec.leaf));
    for k in ["height", "crown", "shape", "trunkClear", "trunkDia", "leaf"] {
        if let Some(v) = ch.get(k) {
            so.insert(k.into(), v.clone());
        }
    }
    let spec = tree_spec(Some(&J::Object(so)))?;
    let seed = if def("seed") { numd(ch.get("seed"), 0.0).floor() } else { t.seed };
    let shaped = pack_spec(&spec) != pack_spec(&t.spec) || (seed != t.seed && !spec.leaf);
    let mut rows = Vec::new();
    if shaped || seed != t.seed {
        rows.push(row("Spec", "IFCTEXT", P::s(&pack_spec(&spec))));
        rows.push(row("Seed", "IFCINTEGER", P::Num(seed)));
    }
    if def("species") {
        let sp = if js_truthy(ch.get("species")) {
            str_of(ch.get("species"))
        } else if js_truthy(ch.get("kind")) {
            str_of(ch.get("kind"))
        } else {
            t.kind.clone()
        };
        rows.push(row("Species", "IFCLABEL", P::s(&sp)));
        rows.push(row(
            "SpeciesName",
            "IFCLABEL",
            P::s(&if js_truthy(ch.get("speciesName")) { str_of(ch.get("speciesName")) } else { String::new() }),
        ));
    }
    if js_truthy(ch.get("kind")) {
        rows.push(row("Kind", "IFCLABEL", P::s(if ch.get("kind").and_then(J::as_str) == Some("shrub") { "shrub" } else { "tree" })));
    }
    if !t.planting.is_empty() {
        rows.push(row("Pinned", "IFCBOOLEAN", P::Bool(true))); // changed by hand: kept through regeneration
    }
    if !rows.is_empty() {
        w.upsert_pset(t.id, TREE_PSET, &rows)?;
    }
    if shaped {
        let f = frame_of(w)?;
        let mut c = Ctx::default();
        let ti = tree_type(w, &spec, seed, &mut c)?;
        // the old relation to the former type goes, the new type takes it
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            let objs = r.a("RelatedObjects").hrefs();
            if objs.contains(&t.id) {
                let keep: Vec<JV> = objs.iter().filter(|h| **h != t.id).map(|h| JV::H(*h)).collect();
                let mut q = w.touch(rid)?;
                if !keep.is_empty() {
                    q.set("RelatedObjects", JV::L(keep));
                    w.write(&mut q)?;
                }
            }
        }
        let tmap = c.types.get(ti).map(|x| x.map).ok_or_else(type_err)?;
        let op = w.operator()?;
        let mi = w.make("IFCMAPPEDITEM", vec![JV::H(tmap), JV::H(op)])?;
        let ctx = w.ctx_of("body")?;
        let (l1, l2) = (w.l("Body"), w.l("MappedRepresentation"));
        let rep = w.make("IFCSHAPEREPRESENTATION", vec![JV::H(ctx), l1, l2, JV::L(vec![JV::H(mi)])])?;
        w.set_shape(t.id, &[rep])?;
        if let Some(x) = c.types.get_mut(ti) {
            x.rel.push(t.id);
        }
        finish_batch(w, &mut c, &f, &[])?;
    }
    if def("x") || def("y") || def("z") {
        let z = if def("z") { numd(ch.get("z"), t.z) } else { z_on(fin.as_ref(), base, x, y) };
        set_place(w, &t, x, y, z)?;
    }
    if let Some(n) = has_text(ch, "name") {
        rename(w, t.id, &n)?;
    }
    Ok(json!({"id": t.id, "ids": [t.id]}))
}

/// `moveTreeIn(w, guid, dx, dy)` (Move, model-modify.js): a tree moved by hand is pinned. → the tree's id.
pub fn move_tree_in(w: &mut W<'_>, guid: &str, dx: f64, dy: f64) -> R<Id> {
    let t = read_trees(w)?.into_iter().find(|x| x.guid == guid).ok_or_else(gone)?;
    let (x, y) = (t.x + dx, t.y + dy);
    let fin = ground_of(w);
    let base = level_z(w)?;
    set_place(w, &t, x, y, z_on(fin.as_ref(), base, x, y))?;
    if !t.planting.is_empty() {
        w.upsert_pset(t.id, TREE_PSET, &[row("Pinned", "IFCBOOLEAN", P::Bool(true))])?;
    }
    Ok(t.id)
}

/// `treesOnGround(w)`: the ground changed (a pad, a brushed height, a new terrain): every tree stands on it again. → how many moved.
pub fn trees_on_ground(w: &mut W<'_>) -> R<usize> {
    let Ok(list) = read_trees(w) else { return Ok(0) };
    if list.is_empty() {
        return Ok(0);
    }
    let Some(fin) = ground_of(w) else { return Ok(0) };
    let mut n = 0;
    for t in &list {
        let z = z_on(Some(&fin), t.z, t.x, t.y);
        if (z - t.z).abs() > 1.0 {
            set_place(w, t, t.x, t.y, z)?;
            n += 1;
        }
    }
    Ok(n)
}
