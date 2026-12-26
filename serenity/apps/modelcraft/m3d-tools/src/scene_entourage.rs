//! scene-entourage.js (0.8 round 2, EG.61) — the model side of "say the scene": where trees and people can stand,
//! planting them, and turning the trees to a season. Everything it makes is a placement in the model's top level on a
//! tag of its own ("Scene trees", "Scene people"), so the person can hide, select and move them, and `clear_scene`
//! takes them away without touching what the person drew. Call every function that changes the model inside
//! `Model::change`. Refusals are [`ToolError`]s with the JS's code, text and next steps.

use cc_m3d::Error;
use cc_m3d::js::{max, min, round};
use cc_m3d::model::{Model, Tag};
use cc_m3d::vec::M4;
use serde_json::{Value, json};

use crate::scene_say::{CLOTHES, PERSON_KINDS, Region, SpreadOpts, TREE_KINDS, UMBRELLAS, habit_of, placement, rng, spread, variants_for};
use crate::starter::{build_entourage, build_umbrella};

pub const SCENE_TREES: &str = "Scene trees";
pub const SCENE_PEOPLE: &str = "Scene people";
const MAX_PLACED: f64 = 400.0;

fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0
}

/// The JS `ToolError` (host.js) or, with an empty code, a plain `Error`: what a refusal says.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolError {
    pub code: String,
    pub message: String,
    pub next: Vec<String>,
}
/// What the scene functions can fail with: a refusal, or a kernel error (a `TypeError` where the JS would throw one).
#[derive(Clone, Debug, PartialEq)]
pub enum SceneError {
    Tool(ToolError),
    Kernel(Error),
}
impl From<Error> for SceneError {
    fn from(e: Error) -> Self {
        SceneError::Kernel(e)
    }
}
fn tool(code: &str, message: String, next: &[&str]) -> SceneError {
    SceneError::Tool(ToolError { code: code.into(), message, next: next.iter().map(|s| (*s).to_string()).collect() })
}
fn plain(message: String) -> SceneError {
    SceneError::Tool(ToolError { code: String::new(), message, next: vec![] })
}
type SRes<T> = Result<T, SceneError>;

/// `sceneKind(model, inst)`: 'tree' | 'person' | 'umbrella' from the component's `starter` mark, else None.
pub fn scene_kind(model: &Model, inst_def: &str) -> Option<&'static str> {
    let s = model.defs.get(inst_def).and_then(|d| d.starter.as_deref()).unwrap_or("");
    if !s.starts_with("scene:") {
        return None;
    }
    let slug = s.split(':').nth(1).unwrap_or("");
    if slug == "umbrella" {
        return Some("umbrella");
    }
    if PERSON_KINDS.contains(&slug) {
        Some("person")
    } else if habit_of(slug).is_some() {
        Some("tree")
    } else {
        None
    }
}

/// How many scene trees, people and umbrellas the model holds.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Counts {
    pub trees: f64,
    pub people: f64,
    pub umbrellas: f64,
}
/// `sceneCounts(model)`.
pub fn scene_counts(model: &Model) -> Counts {
    let mut c = Counts::default();
    if let Some(root) = model.root() {
        for (_, inst) in root.insts.iter() {
            match scene_kind(model, &inst.def) {
                Some("tree") => c.trees += 1.0,
                Some("person") => c.people += 1.0,
                Some("umbrella") => c.umbrellas += 1.0,
                _ => {}
            }
        }
    }
    c
}

fn box_of(model: &Model, inst: &cc_m3d::def::Inst) -> Option<cc_m3d::vec::BBox> {
    model.defs.get(&inst.def)?;
    model.bbox(&inst.def, &inst.m)
}

/// `placesOf(model, {limit})` → (places, total): the placements and big flat faces something can stand on or in.
pub fn places_of(model: &Model, limit: f64) -> (Vec<Value>, f64) {
    let mut out: Vec<(f64, Value)> = Vec::new();
    let Some(root) = model.root() else { return (vec![], 0.0) };
    for (id, inst) in root.insts.iter() {
        if scene_kind(model, &inst.def).is_some() {
            continue;
        }
        let Some(bb) = box_of(model, inst) else { continue };
        let d = model.defs.get(&inst.def);
        let (height, dx, dy) = (bb.max[2] - bb.min[2], bb.max[0] - bb.min[0], bb.max[1] - bb.min[1]);
        let name =
            inst.name.clone().filter(|n| !n.is_empty()).or_else(|| d.map(|d| d.name.clone()).filter(|n| !n.is_empty())).unwrap_or_default();
        out.push((
            dx * dy,
            json!({"instance": id, "name": name, "kind": if height <= 0.6 { "flat" } else { "standing" },
                "bbox": {"min": bb.min.iter().map(|v| r3(*v)).collect::<Vec<_>>(), "max": bb.max.iter().map(|v| r3(*v)).collect::<Vec<_>>()},
                "topZ": r3(bb.max[2]), "height": r3(height), "areaM2": r3(dx * dy)}),
        ));
    }
    for (id, f) in root.faces.iter() {
        if f.hidden {
            continue;
        }
        let n = cc_m3d::def::face_normal(root, f);
        if n[2].abs() < 0.98 {
            continue;
        }
        let area = cc_m3d::def::face_area(root, f);
        if area < 4.0 {
            continue;
        }
        let Some(pts) = cc_m3d::def::f_pts(root, f).into_iter().next() else { continue };
        let z = pts.first().map_or(f64::NAN, |p| p[2]);
        let fold = |g: fn(f64, f64) -> f64, s: f64, k: usize| pts.iter().fold(s, |a, p| g(a, p[k]));
        let (x0, y0, x1, y1) =
            (fold(min, f64::INFINITY, 0), fold(min, f64::INFINITY, 1), fold(max, f64::NEG_INFINITY, 0), fold(max, f64::NEG_INFINITY, 1));
        out.push((
            area,
            json!({"face": id, "name": "", "kind": "flat", "bbox": {"min": [r3(x0), r3(y0), r3(z)], "max": [r3(x1), r3(y1), r3(z)]},
                "topZ": r3(z), "height": 0, "areaM2": r3(area)}),
        ));
    }
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let total = out.len() as f64;
    let take = if limit.is_finite() { limit.max(0.0) as usize } else { usize::MAX };
    (out.into_iter().take(take).map(|p| p.1).collect(), total)
}

fn in_polygon(poly: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > y) != (b[1] > y) && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// What the person named: exactly one of instance, face, rect or line (typed here; a `z` is a number or absent).
#[derive(Clone, Debug, Default)]
pub struct Where {
    pub instance: Option<f64>,
    pub face: Option<f64>,
    pub rect: Option<[f64; 4]>,
    pub line: Option<[[f64; 2]; 2]>,
    pub z: Option<f64>,
}
/// What `regionFor` gives: the region for `spread`, the height things stand at, the boxes to keep clear.
#[derive(Clone, Debug)]
pub struct Ground {
    pub rect: [f64; 4],
    pub poly: Option<Vec<[f64; 2]>>,
    pub line: Option<[[f64; 2]; 2]>,
    pub z: f64,
    pub avoid: Vec<[f64; 4]>,
    pub label: String,
    pub tall: bool,
}
impl Ground {
    /// The `spread` region this ground is.
    pub fn with_region<T>(&self, f: impl FnOnce(&Region) -> T) -> T {
        if let Some(l) = self.line {
            return f(&Region::Line(l));
        }
        match &self.poly {
            Some(p) => {
                let inside = |x: f64, y: f64| in_polygon(p, x, y);
                f(&Region::Rect(self.rect, Some(&inside)))
            }
            None => f(&Region::Rect(self.rect, None)),
        }
    }
}

fn clear(boxes: &[cc_m3d::vec::BBox], z: f64) -> Vec<[f64; 4]> {
    boxes.iter().filter(|b| b.max[2] > z + 0.3 && b.min[2] < z + 2.5).map(|b| [b.min[0], b.min[1], b.max[0], b.max[1]]).collect()
}
fn standing(model: &Model, skip: Option<f64>) -> Vec<cc_m3d::vec::BBox> {
    let mut keep = Vec::new();
    if let Some(root) = model.root() {
        for (id, inst) in root.insts.iter() {
            if Some(id) == skip || scene_kind(model, &inst.def).is_some() {
                continue;
            }
            if let Some(bb) = box_of(model, inst) {
                if bb.max[2] - bb.min[2] > 0.6 {
                    keep.push(bb);
                }
            }
        }
    }
    keep
}

/// `regionFor(model, where)`.
pub fn region_for(model: &Model, w: &Where) -> SRes<Ground> {
    let named = [w.instance.is_some(), w.face.is_some(), w.rect.is_some(), w.line.is_some()];
    if named.iter().filter(|b| **b).count() != 1 {
        return Err(tool(
            "invalid_argument",
            "Name where with exactly one of instance, face, rect or line.".into(),
            &["Call places_list for the ids of places that fit.", "Or give rect [x0, y0, x1, y1] or line [[x, y], [x, y]] in metres."],
        ));
    }
    let root = model.root().ok_or(Error::Type)?;
    if let Some(iid) = w.instance {
        let inst = root.insts.get(iid).filter(|i| scene_kind(model, &i.def).is_none());
        let Some(inst) = inst else {
            return Err(tool(
                "not_found",
                format!("There is no placement {} to stand things on.", cc_m3d::js::num_str(iid)),
                &["Call places_list for the ids."],
            ));
        };
        let Some(bb) = box_of(model, inst) else {
            return Err(tool("not_found", "That placement has no geometry.".into(), &["Call places_list for the ids."]));
        };
        let z = w.z.unwrap_or(bb.max[2]);
        let d = model.defs.get(&inst.def);
        let label = inst
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| d.map(|d| d.name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| format!("placement {}", cc_m3d::js::num_str(iid)));
        return Ok(Ground {
            rect: [bb.min[0], bb.min[1], bb.max[0], bb.max[1]],
            poly: None,
            line: None,
            z,
            avoid: clear(&standing(model, Some(iid)), z),
            label,
            tall: bb.max[2] - bb.min[2] > 3.0,
        });
    }
    if let Some(fid) = w.face {
        let Some(f) = root.faces.get(fid) else {
            return Err(tool(
                "not_found",
                format!("There is no loose face {} at the top level.", cc_m3d::js::num_str(fid)),
                &["Call places_list for ids of flat faces."],
            ));
        };
        let pts = cc_m3d::def::f_pts(root, f).into_iter().next().ok_or(Error::Type)?;
        let fold = |g: fn(f64, f64) -> f64, s: f64, k: usize| pts.iter().fold(s, |a, p| g(a, p[k]));
        let poly: Vec<[f64; 2]> = pts.iter().map(|p| [p[0], p[1]]).collect();
        let z = w.z.unwrap_or_else(|| pts.first().map_or(f64::NAN, |p| p[2]));
        return Ok(Ground {
            rect: [
                fold(min, f64::INFINITY, 0),
                fold(min, f64::INFINITY, 1),
                fold(max, f64::NEG_INFINITY, 0),
                fold(max, f64::NEG_INFINITY, 1),
            ],
            poly: Some(poly),
            line: None,
            z,
            avoid: clear(&standing(model, None), z),
            label: format!("face {}", cc_m3d::js::num_str(fid)),
            tall: false,
        });
    }
    let z = w.z.unwrap_or(0.0);
    let avoid = clear(&standing(model, None), z);
    if let Some([x0, y0, x1, y1]) = w.rect {
        return Ok(Ground {
            rect: [min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1)],
            poly: None,
            line: None,
            z,
            avoid,
            label: "the rectangle".into(),
            tall: false,
        });
    }
    Ok(Ground { rect: [0.0; 4], poly: None, line: w.line, z, avoid, label: "the line".into(), tall: false })
}

fn find_comp(model: &Model, mark: &str) -> Option<String> {
    model.defs.values().find(|d| d.kind == "component" && d.starter.as_deref() == Some(mark)).map(|d| d.id.clone())
}
fn strip_group(slug: &str) -> String {
    for p in ["tree-", "shrub-", "hedge-"] {
        if let Some(rest) = slug.strip_prefix(p) {
            return format!("{} {rest}", &p[..p.len() - 1]);
        }
    }
    slug.to_string()
}
/// A look: a key, the recolours and the omitted parts (what `variantsFor` gives).
fn look_of(v: &Value) -> (String, Vec<(String, String)>, Vec<String>) {
    let key = v["key"].as_str().unwrap_or("").to_string();
    let rc = v["recolor"]
        .as_object()
        .map(|m| m.iter().map(|(k, c)| (k.clone(), c.as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    let om = v["omit"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    (key, rc, om)
}
fn tree_def(model: &mut Model, slug: &str, v: &Value) -> SRes<String> {
    let (key, rc, om) = look_of(v);
    if let Some(id) = find_comp(model, &format!("scene:{slug}:{key}")) {
        return Ok(id);
    }
    let rcr: Vec<(&str, &str)> = rc.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let omr: Vec<&str> = om.iter().map(String::as_str).collect();
    let name = format!("Scene {} {key}", strip_group(slug));
    Ok(build_entourage(model, slug, Some(&name), &rcr, &omr, &key)?.ok_or(Error::Type)?)
}
fn person_def(model: &mut Model, slug: &str, clothes: &str) -> SRes<String> {
    let tail: String = clothes.chars().skip(1).collect();
    if let Some(id) = find_comp(model, &format!("scene:{slug}:{tail}")) {
        return Ok(id);
    }
    let name = format!("Scene {} {tail}", slug.replace('-', " "));
    Ok(build_entourage(model, slug, Some(&name), &[("clothes", clothes)], &[], &tail)?.ok_or(Error::Type)?)
}
fn umbrella_def(model: &mut Model, color: &str) -> SRes<String> {
    let tail: String = color.chars().skip(1).collect();
    if let Some(id) = find_comp(model, &format!("scene:umbrella:{tail}")) {
        return Ok(id);
    }
    Ok(build_umbrella(model, color, Some(&format!("Scene umbrella {tail}")))?)
}
/// `ensureTag(model, name)`.
pub fn ensure_tag(model: &mut Model, name: &str) -> String {
    if model.tag(name).is_none() {
        model.tags.push(Tag { name: name.to_string(), hidden: false });
    }
    name.to_string()
}
fn put(model: &mut Model, def_id: &str, m: &M4, tag: &str, name: &str) -> SRes<f64> {
    let root = model.def_mut("root").ok_or(Error::Type)?;
    let iid = cc_m3d::model::place(root, def_id, m);
    if let Some(inst) = root.insts.get_mut(iid) {
        inst.tag = Some(tag.to_string());
        if !name.is_empty() {
            inst.name = Some(name.to_string());
        }
    }
    Ok(iid)
}

/// `seedOf(model, n)`: a seed that differs from one call to the next on the same model but not between runs.
pub fn seed_of(model: &Model, n: f64) -> f64 {
    1000.0 + n * 7919.0 + model.root().map_or(0.0, |r| r.insts.len() as f64)
}

/// JS `a ^ b` on numbers: both through ToInt32.
fn xor32(a: f64, b: u32) -> f64 {
    let ai = if a.is_finite() { a.trunc().rem_euclid(4294967296.0) as u32 as i32 } else { 0 };
    f64::from(ai ^ (b as i32))
}

/// The options of `plantTrees`.
#[derive(Clone, Debug)]
pub struct TreeOpts {
    pub kind: String,
    pub count: f64,
    pub where_: Where,
    pub season: String,
    pub seed: Option<f64>,
    pub min_dist: Option<f64>,
    pub jitter: Option<f64>,
}
impl Default for TreeOpts {
    fn default() -> Self {
        Self {
            kind: "tree-deciduous-6m".into(),
            count: 5.0,
            where_: Where::default(),
            season: "summer".into(),
            seed: None,
            min_dist: None,
            jitter: None,
        }
    }
}
/// What `plantTrees` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Planted {
    pub placed: Vec<f64>,
    pub short: f64,
    pub z: f64,
    pub label: String,
    pub warning: bool,
}

fn crown_of(kind: &str) -> f64 {
    match kind {
        "tree-deciduous-6m" => 4.7,
        "tree-deciduous-10m" => 7.8,
        "tree-ornamental-4m" => 3.1,
        "tree-conifer-8m" => 3.2,
        "tree-columnar-7m" => 1.6,
        "tree-birch-9m" => 4.6,
        "tree-palm-8m" => 5.6,
        "shrub-round-1200" => 1.2,
        "shrub-small-600" => 0.6,
        "hedge-2000" => 2.0,
        _ => f64::NAN,
    }
}

/// `plantTrees(model, opts)`.
pub fn plant_trees(model: &mut Model, o: &TreeOpts) -> SRes<Planted> {
    if !TREE_KINDS.contains(&o.kind.as_str()) {
        return Err(tool(
            "invalid_argument",
            format!("Unknown tree kind \"{}\".", o.kind),
            &[&format!("Use one of: {}.", TREE_KINDS.join(", "))],
        ));
    }
    if scene_counts(model).trees + o.count > MAX_PLACED {
        return Err(tool(
            "too_large",
            format!("The scene holds at most {} trees.", MAX_PLACED),
            &["Call entourage_delete to clear some first."],
        ));
    }
    let g = region_for(model, &o.where_)?;
    let variants = variants_for(&o.kind, &o.season).map_err(plain)?;
    let vs = variants.as_array().cloned().unwrap_or_default();
    let crown = crown_of(&o.kind);
    let sd = match o.seed {
        Some(s) if s.is_finite() => s,
        _ => seed_of(model, o.count),
    };
    let so = SpreadOpts {
        min_dist: max(0.5, o.min_dist.unwrap_or(crown * 0.9)),
        seed: sd,
        avoid: g.avoid.clone(),
        keep: vec![],
        jitter: o.jitter.unwrap_or(0.3),
        margin: min(crown / 2.0, 1.5),
    };
    let (points, short) = g.with_region(|r| spread(r, o.count, &so));
    let mut rnd = rng(xor32(sd, 0x9e37_79b9));
    let tag = ensure_tag(model, SCENE_TREES);
    let mut placed = Vec::new();
    for p in points {
        let v = vs.get((rnd.next() * vs.len() as f64).floor() as usize).cloned().ok_or(Error::Type)?;
        let def = tree_def(model, &o.kind, &v)?;
        let yaw = rnd.next() * std::f64::consts::PI * 2.0;
        let m = placement(p[0], p[1], g.z, yaw, 0.9 + rnd.next() * 0.2);
        placed.push(put(model, &def, &m, &tag, &format!("Scene {}", o.kind))?);
    }
    Ok(Planted { placed, short, z: r3(g.z), label: g.label.clone(), warning: g.tall })
}

/// The options of `plantPeople`.
#[derive(Clone, Debug)]
pub struct PeopleOpts {
    pub count: f64,
    pub where_: Where,
    pub mix: Vec<String>,
    pub umbrellas: bool,
    pub seed: Option<f64>,
}
impl Default for PeopleOpts {
    fn default() -> Self {
        Self {
            count: 6.0,
            where_: Where::default(),
            mix: PERSON_KINDS.iter().map(|s| (*s).to_string()).collect(),
            umbrellas: false,
            seed: None,
        }
    }
}
/// What `plantPeople` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct PeoplePlanted {
    pub placed: Vec<f64>,
    pub umbrellas: Vec<f64>,
    pub short: f64,
    pub z: f64,
    pub label: String,
}

/// `plantPeople(model, opts)`.
pub fn plant_people(model: &mut Model, o: &PeopleOpts) -> SRes<PeoplePlanted> {
    let base: Vec<String> = if o.mix.is_empty() { PERSON_KINDS.iter().map(|s| (*s).to_string()).collect() } else { o.mix.clone() };
    let kinds: Vec<String> = base.into_iter().filter(|k| PERSON_KINDS.contains(&k.as_str())).collect();
    if kinds.is_empty() {
        return Err(tool("invalid_argument", "mix names no known figure.".into(), &[&format!("Use any of: {}.", PERSON_KINDS.join(", "))]));
    }
    if scene_counts(model).people + o.count > MAX_PLACED {
        return Err(tool(
            "too_large",
            format!("The scene holds at most {} people.", MAX_PLACED),
            &["Call entourage_delete to clear some first."],
        ));
    }
    let g = region_for(model, &o.where_)?;
    let sd = match o.seed {
        Some(s) if s.is_finite() => s,
        _ => seed_of(model, o.count + 31.0),
    };
    let so = SpreadOpts {
        min_dist: if o.umbrellas { 1.4 } else { 0.9 },
        seed: sd,
        avoid: g.avoid.clone(),
        keep: vec![],
        margin: 0.4,
        jitter: 0.5,
    };
    let (points, short) = g.with_region(|r| spread(r, o.count, &so));
    let mut rnd = rng(xor32(sd, 0x85eb_ca6b));
    let tag = ensure_tag(model, SCENE_PEOPLE);
    let (mut placed, mut um) = (Vec::new(), Vec::new());
    use cc_m3d::jsmath::JsMath;
    let heading = g.line.map(|l| (l[1][1] - l[0][1]).jatan2(l[1][0] - l[0][0]));
    for p in points {
        let kind = kinds.get((rnd.next() * kinds.len() as f64).floor() as usize).cloned().ok_or(Error::Type)?;
        let clothes = CLOTHES.get((rnd.next() * CLOTHES.len() as f64).floor() as usize).copied().ok_or(Error::Type)?;
        let yaw = match heading {
            Some(h) => {
                let flip = if rnd.next() < 0.5 { std::f64::consts::PI } else { 0.0 };
                h + std::f64::consts::PI / 2.0 + flip + (rnd.next() - 0.5) * 0.3
            }
            None => rnd.next() * std::f64::consts::PI * 2.0,
        };
        let m = placement(p[0], p[1], g.z, yaw, 0.97 + rnd.next() * 0.06);
        let def = person_def(model, &kind, clothes)?;
        placed.push(put(model, &def, &m, &tag, &format!("Scene {kind}"))?);
        if o.umbrellas && kind != "child-standing" {
            let color = UMBRELLAS.get((rnd.next() * UMBRELLAS.len() as f64).floor() as usize).copied().ok_or(Error::Type)?;
            let ud = umbrella_def(model, color)?;
            um.push(put(model, &ud, &m, &tag, "Scene umbrella")?);
        }
    }
    Ok(PeoplePlanted { placed, umbrellas: um, short, z: r3(g.z), label: g.label.clone() })
}

/// `setTreeSeason(model, season)` → (changed, trees).
pub fn set_tree_season(model: &mut Model, season: &str) -> SRes<(f64, f64)> {
    let (mut changed, mut trees) = (0.0, 0.0);
    let ids: Vec<f64> = model.root().map(|r| r.insts.iter().map(|(id, _)| id).collect()).unwrap_or_default();
    for id in ids {
        let Some((def, m)) = model.root().and_then(|r| r.insts.get(id)).map(|i| (i.def.clone(), i.m)) else { continue };
        if scene_kind(model, &def) != Some("tree") {
            continue;
        }
        trees += 1.0;
        let slug = model.defs.get(&def).and_then(|d| d.starter.as_deref()).and_then(|s| s.split(':').nth(1)).unwrap_or("").to_string();
        let vs = variants_for(&slug, season).map_err(plain)?;
        let vs = vs.as_array().cloned().unwrap_or_default();
        let at = (round(m[12] * 7.0 + m[13] * 13.0)).abs() % vs.len() as f64;
        let v = vs.get(at as usize).cloned().ok_or(Error::Type)?;
        let next = tree_def(model, &slug, &v)?;
        if next != def {
            if let Some(i) = model.def_mut("root").and_then(|r| r.insts.get_mut(id)) {
                i.def = next;
            }
            changed += 1.0;
        }
    }
    Ok((changed, trees))
}

/// `clearScene(model, what)` → how many placements went ('trees', 'people', anything else = all).
pub fn clear_scene(model: &mut Model, what: &str) -> f64 {
    let kinds: &[&str] = match what {
        "trees" => &["tree"],
        "people" => &["person", "umbrella"],
        _ => &["tree", "person", "umbrella"],
    };
    let ids: Vec<f64> = model
        .root()
        .map(|r| r.insts.iter().filter(|(_, i)| scene_kind(model, &i.def).is_some_and(|k| kinds.contains(&k))).map(|(id, _)| id).collect())
        .unwrap_or_default();
    if let Some(root) = model.def_mut("root") {
        for id in &ids {
            root.insts.delete(*id);
        }
    }
    ids.len() as f64
}
