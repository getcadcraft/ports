//! landscape/planted.js (0.17.0) and `placed` of landscape/planting.js: planted areas as objects (a lawn, bed, meadow or groundcover with a
//! build-up, a plant mix and an optional finished level), clipped around paving, paths, walls, kerbs, ramps and steps that overlap them, and
//! every plant of a project with its ground elevation. A planted area is the project's `landscape.areas[]` row as JSON; lengths and depths
//! are in project units.
//!
//! Not here: the screen-only helpers of planted.js (none) and the exporters that need other modules' types (`areaScene` is
//! [`area_scene`], `areaElements` are the IFC element rows as JSON).

use crate::geo::P2;
use crate::hardscape::{XY, clean_link, offset_line, str_n};
use crate::js::{self, arr, fin, truthy};
use crate::landscape_areas::{Region, clip_region};
use crate::landscape_planting::{BedFill, Index, bed_fill, hedge_fill};
use crate::tr;
use serde_json::{Map, Value, json};

pub const AREA_KINDS: [&str; 4] = ["lawn", "bed", "meadow", "groundcover"];
pub const EDGINGS: [&str; 6] = ["", "steel", "timber", "brick", "concrete", "plastic"];
pub const MAX_AREAS: usize = 2000;

/// `/^[a-z0-9-]{1,max}$/.test(String(v))`.
fn is_key(v: Option<&Value>, max: usize) -> bool {
    let s = js::string_of(v);
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// `/^l\d{1,16}$/.test(String(v))`.
fn is_l_id(v: Option<&Value>) -> bool {
    let s = js::string_of(v);
    s.strip_prefix('l').is_some_and(|d| !d.is_empty() && d.len() <= 16 && d.bytes().all(|b| b.is_ascii_digit()))
}
/// `depth(v, d)`: a finite number from 0 up to (not including) 100, else the default.
fn depth(v: Option<&Value>, d: f64) -> f64 {
    match fin(v) {
        Some(x) if (0.0..100.0).contains(&x) => x,
        _ => d,
    }
}

/// The typical build-up of an area kind: `{ topsoil, mulch, membrane, edging }` (a designer sets the real ones), in project units.
#[derive(Clone, Debug, PartialEq)]
pub struct Buildup {
    pub topsoil: f64,
    pub mulch: f64,
    pub membrane: bool,
    pub edging: &'static str,
}
/// `areaDefaults(kind, units)`.
pub fn area_defaults(kind: &str, units: &str) -> Buildup {
    let m = units == "m";
    let l = |mv: f64| if m { mv } else { js::round((mv / 0.3048) * 100.0) / 100.0 };
    let (t, mu, e) = match kind {
        "lawn" => (0.15, 0.0, ""),
        "bed" => (0.3, 0.075, "steel"),
        "meadow" => (0.1, 0.0, ""),
        "groundcover" => (0.2, 0.05, ""),
        _ => (0.3, 0.075, ""),
    };
    Buildup { topsoil: l(t), mulch: l(mu), membrane: false, edging: e }
}

/// `cleanAreas(list, units)`: the project file's planted areas (untrusted); bad rows are dropped.
pub fn clean_areas(list: Option<&Value>, units: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let Some(list) = list.and_then(Value::as_array) else { return out };
    for a in list.iter().take(MAX_AREAS) {
        if !a.is_object() || !is_l_id(a.get("id")) {
            continue;
        }
        let kind = a.get("kind").and_then(Value::as_str).filter(|k| AREA_KINDS.contains(k)).unwrap_or("bed");
        let pts: Vec<Value> = arr(a.get("pts"))
            .iter()
            .take(5000)
            .filter_map(|q| XY(Some(q)))
            .map(|p| json!({ "x": js::jnum(p.x), "y": js::jnum(p.y) }))
            .collect();
        if pts.len() < 3 {
            continue;
        }
        let d = area_defaults(kind, units);
        let empty = Value::Null;
        let b = a.get("buildup").filter(|b| b.is_object()).unwrap_or(&empty);
        let mix: Vec<Value> = arr(a.get("mix"))
            .iter()
            .take(20)
            .filter(|m| m.is_object() && is_key(m.get("key"), 64) && fin(m.get("pct")).is_some_and(|p| p > 0.0 && p <= 100.0))
            .map(|m| {
                let mut o = Map::new();
                o.insert("key".into(), m.get("key").cloned().unwrap_or(Value::Null));
                o.insert("pct".into(), m.get("pct").cloned().unwrap_or(Value::Null));
                for k in ["cv", "sup"] {
                    if truthy(m.get(k)) && is_key(Some(&json!(js::string_or_empty(m.get(k)))), 40) {
                        o.insert(k.into(), m.get(k).cloned().unwrap_or(Value::Null));
                    }
                }
                Value::Object(o)
            })
            .collect();
        let name = str_n(a.get("name"), 120);
        let name = if name.is_empty() { crate::i18n::t(&format!("ls.a.k.{kind}"), &[]) } else { name };
        let spacing = fin(a.get("spacing")).filter(|s| *s >= 0.05 && *s <= 50.0);
        let angle = fin(a.get("angle")).map_or(0.0, |x| ((x % 360.0) + 360.0) % 360.0);
        let seed = match a.get("seed").and_then(Value::as_f64) {
            Some(s) if js::is_integer(s) => s.trunc().rem_euclid(4_294_967_296.0),
            _ => 1.0,
        };
        let level = fin(a.get("level")).filter(|l| l.abs() < 1e6);
        let edging = b.get("edging").and_then(Value::as_str).filter(|e| EDGINGS.contains(e)).unwrap_or(d.edging);
        let mut row = Map::new();
        row.insert("id".into(), a.get("id").cloned().unwrap_or(Value::Null));
        row.insert("kind".into(), json!(kind));
        row.insert("name".into(), json!(name));
        row.insert("pts".into(), Value::Array(pts));
        row.insert(
            "buildup".into(),
            json!({ "topsoil": depth(b.get("topsoil"), d.topsoil), "mulch": depth(b.get("mulch"), d.mulch),
                "membrane": b.get("membrane") == Some(&Value::Bool(true)), "edging": edging }),
        );
        row.insert("mix".into(), Value::Array(mix));
        row.insert("spacing".into(), spacing.map_or(Value::Null, js::jnum));
        row.insert(
            "pattern".into(),
            json!(if a.get("pattern").and_then(Value::as_str) == Some("square") { "square" } else { "triangular" }),
        );
        row.insert("angle".into(), js::jnum(angle));
        row.insert("seed".into(), js::jnum(seed));
        row.insert("level".into(), level.map_or(Value::Null, js::jnum));
        row.insert("clip".into(), json!(a.get("clip") != Some(&Value::Bool(false))));
        if let Some(l) = clean_link(a.get("link")) {
            row.insert("link".into(), l);
        }
        out.push(Value::Object(row));
    }
    out
}

/// The plan footprint of a hardscape item (what a planted area clips around).
#[derive(Clone, Debug)]
pub struct Obstacle {
    pub id: Value,
    pub kind: String,
    pub pts: Vec<P2>,
}
fn pts_of(v: Option<&Value>) -> Vec<P2> {
    arr(v).iter().map(|p| P2 { x: js::number(p.get("x")), y: js::number(p.get("y")) }).collect()
}
/// `strip(pts, w)`: a line of width `w` as a closed outline, or none.
fn strip(pts: &[P2], w: f64) -> Option<Vec<P2>> {
    if pts.len() >= 2 && w > 0.0 {
        let mut out = offset_line(pts, w / 2.0);
        let mut back = offset_line(pts, -w / 2.0);
        back.reverse();
        out.extend(back);
        Some(out)
    } else {
        None
    }
}
/// `obstacles(ls)`: the plan footprints of hardscape.
pub fn obstacles(ls: &Value) -> Vec<Obstacle> {
    let mut out = Vec::new();
    for h in arr(ls.get("hardscape")) {
        let pts = pts_of(h.get("pts"));
        let kind = js::string_or_empty(h.get("kind"));
        let w = |k: &str| js::number(h.get(k));
        let shape = match kind.as_str() {
            "paving" => Some(pts),
            "path" | "ramp" => strip(&pts, w("width")),
            "wall" => strip(&pts, w("thickness")),
            "kerb" => strip(&pts, w("width")),
            "steps" => strip(&pts.iter().take(2).copied().collect::<Vec<_>>(), w("width")),
            _ => None,
        };
        if let Some(p) = shape.filter(|p| p.len() >= 3) {
            out.push(Obstacle { id: h.get("id").cloned().unwrap_or(Value::Null), kind, pts: p });
        }
    }
    out
}

/// `areaRegion(a, ls)`: the area minus what overlaps it.
pub fn area_region(a: &Value, ls: &Value) -> Region {
    let obs = if truthy(a.get("clip")) { obstacles(ls) } else { Vec::new() };
    let holes: Vec<Vec<P2>> = obs.into_iter().map(|o| o.pts).collect();
    clip_region(&pts_of(a.get("pts")), &holes, crate::landscape_areas::MAX_EDGES)
}

fn as_bed(a: &Value) -> Value {
    json!({ "id": a.get("id"), "pts": a.get("pts"), "mix": a.get("mix"), "spacing": a.get("spacing"), "pattern": a.get("pattern"),
        "angle": a.get("angle"), "seed": a.get("seed") })
}
/// `cutDist(region, x, y)`: the distance to the nearest piece of the region's boundary that runs against a hole.
fn cut_dist(region: &Region, x: f64, y: f64) -> f64 {
    let mut d = f64::INFINITY;
    for e in region.edges.iter().filter(|e| e.cut) {
        let (dx, dy) = (e.b.x - e.a.x, e.b.y - e.a.y);
        let l = dx * dx + dy * dy;
        let tt = if l != 0.0 { js::max(0.0, js::min(1.0, ((x - e.a.x) * dx + (y - e.a.y) * dy) / l)) } else { 0.0 };
        d = js::min(d, js::hypot(x - e.a.x - tt * dx, y - e.a.y - tt * dy));
    }
    d
}
/// `areaFill(a, ls, index, units, region)`: the bed fill, clipped. A place is kept when it is in what is left and at least half a spacing
/// from a cut edge (the outline's margin is the bed fill's own).
pub fn area_fill(a: &Value, region: &Region, index: &Index, units: &str) -> BedFill {
    if arr(a.get("mix")).is_empty() {
        return BedFill { pts: Vec::new(), counts: Vec::new(), mix_counts: Vec::new(), spacing: 0.0, area: region.area, capped: false };
    }
    let keep = |x: f64, y: f64, s: f64| region.inside(x, y) && (region.cut_length == 0.0 || cut_dist(region, x, y) >= s / 2.0 - 1e-9);
    bed_fill(&as_bed(a), index, units, Some(&keep))
}

/// What `areaQuantities` gives.
#[derive(Clone, Debug)]
pub struct AreaQty {
    pub area: f64,
    pub perimeter: f64,
    pub edging: f64,
    pub topsoil: f64,
    pub mulch: f64,
    pub membrane: f64,
    pub plants: usize,
    pub mix_counts: Vec<f64>,
    pub counts: Vec<(String, f64)>,
    /// `region.cutLength > 0`
    pub clipped: bool,
    pub region: Region,
    pub fill: BedFill,
}
/// `areaQuantities(a, ls, index, units)`.
pub fn area_quantities(a: &Value, ls: &Value, index: &Index, units: &str) -> AreaQty {
    let region = area_region(a, ls);
    let fill = area_fill(a, &region, index, units);
    let b = a.get("buildup");
    let g = |k: &str| js::number(b.and_then(|b| b.get(k)));
    let edging = b.and_then(|b| b.get("edging")).and_then(Value::as_str).is_some_and(|e| !e.is_empty());
    AreaQty {
        area: region.area,
        perimeter: region.perimeter,
        edging: if edging { region.outline_length } else { 0.0 },
        topsoil: region.area * g("topsoil"),
        mulch: region.area * g("mulch"),
        membrane: if b.and_then(|b| b.get("membrane")).is_some_and(|m| truthy(Some(m))) { region.area } else { 0.0 },
        plants: fill.pts.len(),
        mix_counts: fill.mix_counts.clone(),
        counts: fill.counts.clone(),
        clipped: region.cut_length > 0.0,
        region,
        fill,
    }
}

/// `areaGradeItems(ls)`: a finished level makes the area a modifier of the proposed ground (flat at that level inside its outline). Each
/// item is `{ id, kind: 'ls-planted', name, patch }` with the patch the JavaScript's `patch()` returns.
pub fn area_grade_items(ls: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for a in arr(ls.get("areas")) {
        let Some(level) = a.get("level").filter(|l| !l.is_null()) else { continue };
        let pts = arr(a.get("pts"));
        let xy = |q: &Value| json!({ "x": q.get("x"), "y": q.get("y") });
        let mut ring: Vec<Value> = pts.iter().map(|q| json!({ "x": q.get("x"), "y": q.get("y"), "z": level })).collect();
        if let Some(f) = pts.first() {
            ring.push(json!({ "x": f.get("x"), "y": f.get("y"), "z": level }));
        }
        out.push(json!({
            "id": a.get("id"), "kind": "ls-planted", "name": a.get("name"),
            "patch": { "problems": [], "region": pts.iter().map(xy).collect::<Vec<_>>(), "points": [],
                "breaklines": [{ "name": a.get("name"), "pts": ring }], "info": { "kind": "planted", "z0": level } },
        }));
    }
    out
}

/// One row of `areaScene`: the area, its clipped region and its fill.
pub struct SceneArea {
    pub a: Value,
    pub region: Region,
    pub fill: BedFill,
}
/// `areaScene(ls, index, units)`.
pub fn area_scene(ls: &Value, index: &Index, units: &str) -> Vec<SceneArea> {
    arr(ls.get("areas"))
        .iter()
        .map(|a| {
            let region = area_region(a, ls);
            let fill = area_fill(a, &region, index, units);
            SceneArea { a: a.clone(), region, fill }
        })
        .collect()
}

/// `areaQuantityItems(ls, index, units)`: TakeoffCraft's quantity rows.
pub fn area_quantity_items(ls: &Value, index: &Index, units: &str) -> Vec<Value> {
    let m = units == "m";
    let (ua, ul, uv) = if m { ("m\u{b2}", "m", "m\u{b3}") } else { ("SF", "LF", "CY") };
    let v_per = if m { 1.0 } else { 27.0 };
    let r2 = |v: f64| js::round(v * 100.0) / 100.0;
    let mut out = Vec::new();
    for a in arr(ls.get("areas")) {
        let q = area_quantities(a, ls, index, units);
        let id = js::string_of(a.get("id"));
        let k = format!("area:{id}");
        let name = js::string_of(a.get("name"));
        let row = |suffix: &str, text: String, unit: &str, qty: f64| json!({ "key": format!("{k}:{suffix}"), "name": text, "unit": unit, "qty": js::jnum(qty) });
        out.push(row("area", tr!("ls.a.q.area", name = name.as_str()), ua, r2(q.area)));
        if q.topsoil != 0.0 {
            out.push(row("topsoil", tr!("ls.a.q.topsoil", name = name.as_str()), uv, r2(q.topsoil / v_per)));
        }
        if q.mulch != 0.0 {
            out.push(row("mulch", tr!("ls.a.q.mulch", name = name.as_str()), uv, r2(q.mulch / v_per)));
        }
        if q.membrane != 0.0 {
            out.push(row("membrane", tr!("ls.a.q.membrane", name = name.as_str()), ua, r2(q.membrane)));
        }
        if q.edging != 0.0 {
            let edging = js::string_of(a.get("buildup").and_then(|b| b.get("edging")));
            let kind = crate::i18n::t(&format!("ls.a.e.{edging}"), &[]);
            out.push(row("edging", tr!("ls.a.q.edging", name = name.as_str(), kind = kind.as_str()), ul, r2(q.edging)));
        }
    }
    out
}

/// `areaElements(ls, index, units, { zAt })`: IFC, one IfcGeographicElement per area (VEGETATION; a lawn too), its build-up as the prism's
/// depth, and a quantity set. `z_at` is the ground (`None`: 0, as the JavaScript's default `() => 0`).
pub fn area_elements(ls: &Value, index: &Index, units: &str, z_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Vec<Value> {
    let mut out = Vec::new();
    for a in arr(ls.get("areas")) {
        let q = area_quantities(a, ls, index, units);
        let b = a.get("buildup");
        let bn = |k: &str| js::number(b.and_then(|b| b.get(k)));
        let pts = pts_of(a.get("pts"));
        let n = pts.len() as f64;
        let cx = pts.iter().fold(0.0, |v, p| v + p.x) / n;
        let cy = pts.iter().fold(0.0, |v, p| v + p.y) / n;
        let z = match fin(a.get("level")) {
            Some(l) => l,
            None => pts.iter().map(|p| z_at.map_or(Some(0.0), |f| f(p.x, p.y)).unwrap_or(0.0)).fold(0.0, |s, v| s + v) / n,
        };
        let (topsoil, mulch) = (bn("topsoil"), bn("mulch"));
        let mut material = Vec::new();
        if mulch != 0.0 {
            material.push(json!({ "name": tr!("ls.a.l.mulch"), "thickness": js::jnum(mulch) }));
        }
        material.push(json!({ "name": tr!("ls.a.l.topsoil"), "thickness": js::jnum(js::max(0.001, topsoil)) }));
        let mix: Vec<String> = arr(a.get("mix"))
            .iter()
            .map(|m| {
                let key = js::string_of(m.get("key"));
                let name = index
                    .get(&key)
                    .and_then(|s| s.get("botanical"))
                    .filter(|b| truthy(Some(b)))
                    .map_or_else(|| key.clone(), |b| js::to_js_string(b));
                format!("{name} {}%", js::to_js_string(m.get("pct").unwrap_or(&Value::Null)))
            })
            .collect();
        let kind = js::string_of(a.get("kind"));
        let edging = js::string_of(b.and_then(|b| b.get("edging")));
        out.push(json!({
            "cls": "IfcGeographicElement", "predefined": "VEGETATION", "name": a.get("name"), "objectType": format!("Planted area: {kind}"),
            "tag": a.get("id"), "at": { "x": js::jnum(cx), "y": js::jnum(cy), "z": js::jnum(z) },
            "body": { "kind": "prism", "pts": pts.iter().map(|p| json!({ "x": js::jnum(p.x - cx), "y": js::jnum(p.y - cy) })).collect::<Vec<_>>(),
                "z0": js::jnum(-js::max(0.01, topsoil + mulch)), "z1": 0 },
            "material": material,
            "psets": { "CadCraft_PlantedArea": { "Kind": kind, "Edging": edging, "Membrane": b.and_then(|b| b.get("membrane")), "Clipped": q.clipped,
                "PlantCount": q.plants, "Mix": mix.join("; ") } },
            "qsets": { "Qto_CadCraft_PlantedArea": {
                "NetArea": { "kind": "area", "v": js::jnum(q.area) }, "Perimeter": { "kind": "length", "v": js::jnum(q.perimeter) },
                "EdgingLength": { "kind": "length", "v": js::jnum(q.edging) }, "TopsoilVolume": { "kind": "volume", "v": js::jnum(q.topsoil) },
                "MulchVolume": { "kind": "volume", "v": js::jnum(q.mulch) }, "PlantCount": { "kind": "count", "v": q.plants } } },
        }));
    }
    out
}

/// A plant of the project as `placed` lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
    pub z: Option<f64>,
    pub key: String,
    /// `plant`, `bed`, `hedge` or `area`
    pub from: &'static str,
    pub id: Value,
}
/// `placed(ls, index, units, zAt)`: every plant in the project, with its ground elevation when `z_at` is given (a tree on grade follows the
/// grading).
pub fn placed(ls: &Value, index: &Index, units: &str, z_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Vec<Placed> {
    let mut out = Vec::new();
    let g = |x: f64, y: f64| z_at.and_then(|f| f(x, y));
    for p in arr(ls.get("plants")) {
        let (x, y) = (js::number(p.get("x")), js::number(p.get("y")));
        let z = fin(p.get("z")).or_else(|| g(x, y));
        out.push(Placed { x, y, z, key: js::string_of(p.get("key")), from: "plant", id: p.get("id").cloned().unwrap_or(Value::Null) });
    }
    let id = |v: &Value| v.get("id").cloned().unwrap_or(Value::Null);
    for b in arr(ls.get("beds")) {
        for p in bed_fill(b, index, units, None).pts {
            out.push(Placed { x: p.x, y: p.y, z: g(p.x, p.y), key: p.key.unwrap_or_default(), from: "bed", id: id(b) });
        }
    }
    for h in arr(ls.get("hedges")) {
        for p in hedge_fill(h, index, units).pts {
            out.push(Placed { x: p.x, y: p.y, z: g(p.x, p.y), key: p.key.unwrap_or_default(), from: "hedge", id: id(h) });
        }
    }
    for a in arr(ls.get("areas")) {
        let region = area_region(a, ls);
        for p in area_fill(a, &region, index, units).pts {
            out.push(Placed { x: p.x, y: p.y, z: g(p.x, p.y), key: p.key.unwrap_or_default(), from: "area", id: id(a) });
        }
    }
    out
}
