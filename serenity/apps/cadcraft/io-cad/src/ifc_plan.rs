//! ifc-link.js (CadCraft 0.17.0): an IFC building model as a linked drawing, one level as plan linework. The reader and its geometry are
//! `cc-io-ifc` (`IfcFile`, `Geometry`); the plane cut, the chaining and the arc fitting are `cc_cad_geom::ifc_link`. Here: `ifcLevels`
//! ([`ifc_levels`]), `ifcPlan` ([`ifc_plan`]), `parents`, `kindTable`, `refId`/`refIds`, `storeyOf`, `levelsOf` and the helpers they use.
//!
//! Differences from the JavaScript, all of them about the host and not the drawing: `ifcPlan` is not async (`on_progress` is called every
//! [`PROGRESS_EVERY`] elements, not every 100 ms, and `confirm_big` is a plain callback); `report.seconds` is 0 (the caller times the call);
//! the notes of the geometry are in text order (the JavaScript keeps first-seen order); the boolean engine is the caller's `ops`
//! (`setManifold(manifold)`).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cc_cad::js;
use cc_cad_geom::ifc_link::{
    MIN_AREA_MM2, PlanVertex, WELD_MM, area, chain, cut_segments, door_swing, edges_from_above, fit_arcs, straighten,
};
use cc_io_ifc::geo::bool_ops::SolidOps;
use cc_io_ifc::geo::geometry::Geometry;
use cc_io_ifc::model::{Id, IfcFile, id_key};
use cc_io_ifc::schema::Schema;
use cc_io_ifc::value::Value;

/// more triangles than this ask the person first
pub const BIG_TRIANGLES: f64 = 2_000_000.0;
/// a floor slab's top at the level still shows below (mm)
pub const LEVEL_SLACK: f64 = 50.0;
/// elements between two calls of the progress callback
pub const PROGRESS_EVERY: usize = 64;

/// The kinds, their classes and our layer colors (color index).
pub const KINDS: &[(&str, u32, &[&str])] = &[
    ("Wall", 7, &["IFCWALL", "IFCCURTAINWALL"]),
    ("Column", 1, &["IFCCOLUMN"]),
    ("Beam", 6, &["IFCBEAM", "IFCMEMBER"]),
    ("Slab", 8, &["IFCSLAB"]),
    ("Stair", 3, &["IFCSTAIR", "IFCSTAIRFLIGHT", "IFCRAMP", "IFCRAMPFLIGHT"]),
    ("Door", 2, &["IFCDOOR"]),
    ("Window", 4, &["IFCWINDOW"]),
    ("Furniture", 30, &["IFCFURNISHINGELEMENT"]),
    ("Roof", 14, &["IFCROOF"]),
    ("Railing", 5, &["IFCRAILING"]),
    ("Other", 9, &[]),
];
const NOT_DRAWN: &[&str] = &[
    "IFCOPENINGELEMENT",
    "IFCSPACE",
    "IFCSITE",
    "IFCBUILDING",
    "IFCBUILDINGSTOREY",
    "IFCSPATIALZONE",
    "IFCGRID",
    "IFCANNOTATION",
    "IFCVIRTUALELEMENT",
];

/// What went wrong: `code` is the JavaScript's error code (`ifc.bad`, `ifc.cancel`) when it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct IfcLinkError {
    pub code: Option<&'static str>,
    pub message: String,
}
impl IfcLinkError {
    fn bad() -> Self {
        IfcLinkError { code: Some("ifc.bad"), message: "not an IFC file".into() }
    }
    fn other(e: impl std::fmt::Display) -> Self {
        IfcLinkError { code: None, message: e.to_string() }
    }
}
impl std::fmt::Display for IfcLinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
type R<T> = Result<T, IfcLinkError>;

/// One level: `{ id, name, elevation (mm), count, x, y (mm: where the level is placed) }`.
#[derive(Clone, Debug, PartialEq)]
pub struct IfcLevel {
    pub id: Id,
    pub name: String,
    pub elevation: f64,
    pub count: usize,
    pub x: f64,
    pub y: f64,
}

/// `refId(v)`: the number of a `#n` reference, else None.
pub fn ref_id(v: Option<&Value>) -> Option<Id> {
    match v {
        Some(Value::Ref(n)) => Some(*n),
        _ => None,
    }
}

/// `refIds(v)`: the references of a list (anything else gives none).
pub fn ref_ids(v: Option<&Value>) -> Vec<Id> {
    match v {
        Some(Value::List(l)) => l.iter().filter_map(|x| ref_id(Some(x))).collect(),
        _ => Vec::new(),
    }
}

/// `text(v)`: a string, or the string inside a typed value, else "".
pub fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(s)) => s.lossy().into_owned(),
        Some(Value::Typed(t)) => text(Some(&t.1)),
        _ => String::new(),
    }
}

/// `enumOf(v)`: the name of an enumeration value, else "".
pub fn enum_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::Enum(e)) => e.to_string(),
        _ => String::new(),
    }
}

/// `openModel(bytes)`: the file, or `ifc.bad` when it is not Part 21 or has no project.
pub fn open_model(bytes: &[u8]) -> R<IfcFile<'_>> {
    let head = bytes.get(..4096.min(bytes.len())).unwrap_or(&[]);
    if !String::from_utf8_lossy(head).contains("ISO-10303-21") {
        return Err(IfcLinkError::bad());
    }
    let f = IfcFile::open(bytes).map_err(IfcLinkError::other)?;
    if f.of_type("IFCPROJECT", false).is_empty() {
        return Err(IfcLinkError::bad());
    }
    Ok(f)
}

fn param(p: &[Value], i: usize) -> Option<&Value> {
    p.get(i)
}

/// `parents(f)`: child id -> the container or whole it belongs to (the first relation that names it wins).
pub fn parents(f: &IfcFile<'_>) -> R<HashMap<u64, Id>> {
    let mut map: HashMap<u64, Id> = HashMap::new();
    for (ty, one, many) in [("IFCRELCONTAINEDINSPATIALSTRUCTURE", 5usize, 4usize), ("IFCRELAGGREGATES", 4, 5)] {
        for id in f.of_type(ty, true) {
            let p = f.params(id).map_err(IfcLinkError::other)?.unwrap_or(&[]);
            let Some(to) = ref_id(param(p, one)) else { continue };
            for r in ref_ids(param(p, many)) {
                map.entry(id_key(r)).or_insert(to);
            }
        }
    }
    Ok(map)
}

/// `storeyOf(f, up, id)`: the building storey an element is in (itself, or the first container or whole that is one).
pub fn storey_of(f: &IfcFile<'_>, up: &HashMap<u64, Id>, id: Id) -> Option<Id> {
    let mut seen: HashSet<u64> = HashSet::new();
    let mut cur = Some(id);
    while let Some(c) = cur {
        if !seen.insert(id_key(c)) {
            break;
        }
        if f.ty(c) == Some("IFCBUILDINGSTOREY") {
            return Some(c);
        }
        cur = up.get(&id_key(c)).copied();
    }
    None
}

/// `kindTable(schema)`: entity type -> the kind of layer it is drawn on.
pub fn kind_table(schema: &Schema) -> HashMap<String, &'static str> {
    let mut map = HashMap::new();
    for (kind, _, classes) in KINDS {
        for c in *classes {
            for t in schema.subtypes(c).iter() {
                map.insert(t.to_string(), *kind);
            }
        }
    }
    map
}

/// `a.localeCompare(b)` of level names: letters without regard to case first, then lower case before upper case.
fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b).reverse())
}

/// `levelsOf(f, geo)`: the storeys, lowest first, with their height in mm; storeys of one name and height (several buildings) are one level.
/// The second value maps a storey's id to its index in the list.
pub fn levels_of(f: &IfcFile<'_>, geo: &mut Geometry<'_>) -> R<(Vec<IfcLevel>, HashMap<u64, usize>)> {
    let mm = geo.g.length_unit * 1000.0;
    let mut by_key: HashMap<(String, String), usize> = HashMap::new();
    let mut levels: Vec<IfcLevel> = Vec::new();
    let mut of_storey: HashMap<u64, usize> = HashMap::new();
    for id in f.of_type("IFCBUILDINGSTOREY", false) {
        let p = f.params(id).map_err(IfcLinkError::other)?.unwrap_or(&[]);
        let place = ref_id(param(p, 5));
        let at = match place {
            Some(pl) => Some(geo.g.placement(Some(pl), 0).map_err(IfcLinkError::other)?),
            None => None,
        };
        let z = match (&at, param(p, 9)) {
            (Some(m), _) => m[14],
            (None, Some(Value::Num(n))) => *n,
            _ => 0.0,
        };
        let t = text(param(p, 2));
        let name = if !t.is_empty() {
            t
        } else {
            let t = text(param(p, 7));
            if t.is_empty() { "Level".to_string() } else { t }
        };
        let key = (name.clone(), format!("{}", js::round(z * mm) + 0.0));
        let idx = match by_key.get(&key) {
            Some(i) => *i,
            None => {
                levels.push(IfcLevel {
                    id,
                    name,
                    elevation: z * mm,
                    count: 0,
                    x: at.map_or(0.0, |m| m[12] * mm),
                    y: at.map_or(0.0, |m| m[13] * mm),
                });
                by_key.insert(key, levels.len() - 1);
                levels.len() - 1
            }
        };
        of_storey.insert(id_key(id), idx);
    }
    let mut order: Vec<usize> = (0..levels.len()).collect();
    order.sort_by(|&a, &b| {
        let (la, lb) = (&levels[a], &levels[b]);
        let d = la.elevation - lb.elevation;
        if d != 0.0 && !d.is_nan() {
            return if d < 0.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        locale_compare(&la.name, &lb.name)
    });
    let mut pos = vec![0usize; levels.len()];
    for (new, old) in order.iter().enumerate() {
        pos[*old] = new;
    }
    let mut sorted: Vec<IfcLevel> = order.iter().map(|&o| levels[o].clone()).collect();
    for v in of_storey.values_mut() {
        *v = pos[*v];
    }
    // two different levels of one name are told apart
    let mut seen: HashMap<String, usize> = HashMap::new();
    for l in &mut sorted {
        let n = seen.entry(l.name.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            l.name = format!("{} ({})", l.name, n);
        }
    }
    Ok((sorted, of_storey))
}

fn open_geo<'a>(f: &'a IfcFile<'a>, ops: &'a dyn SolidOps) -> R<Geometry<'a>> {
    Geometry::new(f, ops).map_err(IfcLinkError::other)
}

/// `ifcLevels(bytes)`: the levels of an IFC file, lowest first; no geometry is built.
pub fn ifc_levels(bytes: &[u8], ops: &dyn SolidOps) -> R<Vec<IfcLevel>> {
    let f = open_model(bytes)?;
    let mut geo = open_geo(&f, ops)?;
    let (mut levels, of_storey) = levels_of(&f, &mut geo)?;
    let up = parents(&f)?;
    let mut skip: HashSet<String> = HashSet::new();
    for t in NOT_DRAWN {
        skip.extend(f.schema.subtypes(t).iter().map(|s| s.to_string()));
    }
    for key in up.keys() {
        let child = f64::from_bits(*key);
        if f.ty(child).is_some_and(|t| skip.contains(t)) {
            continue;
        }
        if let Some(s) = storey_of(&f, &up, child)
            && let Some(l) = of_storey.get(&id_key(s)).and_then(|i| levels.get_mut(*i))
        {
            l.count += 1;
        }
    }
    Ok(levels)
}

/// One drawn object of the plan; the layer is `IFC-<Kind>` or `IFC-<Kind>-below`.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanEntity {
    Line {
        layer: String,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    /// counterclockwise from `a0` to `a1`
    Arc {
        layer: String,
        cx: f64,
        cy: f64,
        r: f64,
        a0: f64,
        a1: f64,
    },
    Poly {
        layer: String,
        pts: Vec<PlanVertex>,
        closed: bool,
    },
}
impl PlanEntity {
    pub fn layer(&self) -> &str {
        match self {
            PlanEntity::Line { layer, .. } | PlanEntity::Arc { layer, .. } | PlanEntity::Poly { layer, .. } => layer,
        }
    }
}

/// A layer of the plan: `{ name, color, linetype: 'Continuous', lineweight }`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanLayer {
    pub name: String,
    pub color: Option<u32>,
    pub lineweight: u32,
}

/// The options of `ifcPlan` (defaults as in the JavaScript).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanOpts {
    /// the level's name
    pub level: Option<String>,
    /// mm, if the name is gone
    pub elevation: Option<f64>,
    /// mm above the level
    pub cut_height: f64,
    pub below: bool,
    /// where the block's base is, mm
    pub base: Option<(f64, f64)>,
}
impl Default for PlanOpts {
    fn default() -> Self {
        PlanOpts { level: None, elevation: None, cut_height: 1200.0, below: true, base: None }
    }
}

/// `{ x0, y0, x1, y1 }`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// What `ifcPlan` says about the level it drew.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanReport {
    pub level: String,
    pub level_moved: bool,
    pub elements: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub no_shape: BTreeMap<String, usize>,
    pub triangles: f64,
    pub bounds: Option<Bounds>,
    pub openings: bool,
    pub notes: Vec<String>,
    pub seconds: f64,
}

/// `{ entities, layers, blocks: [], meta, levelElevation, report }`
#[derive(Clone, Debug, PartialEq)]
pub struct IfcPlan {
    pub entities: Vec<PlanEntity>,
    pub layers: Vec<PlanLayer>,
    /// `meta.insbase`
    pub insbase: (f64, f64),
    pub level_elevation: f64,
    pub report: PlanReport,
}

/// The callbacks of `ifcPlan`: `on_progress(done, total)` and `confirm_big(triangles) -> go on?`.
#[derive(Default)]
pub struct PlanHooks<'a> {
    pub on_progress: Option<&'a mut dyn FnMut(usize, usize)>,
    pub confirm_big: Option<&'a mut dyn FnMut(f64) -> bool>,
}

struct Piece {
    p: Vec<f64>,
    idx: Vec<usize>,
    zmin: f64,
    zmax: f64,
}

/// `ifcPlan(bytes, opts)`: one level of an IFC building model as plan linework (millimeters, the file's own coordinates).
pub fn ifc_plan(bytes: &[u8], opts: &PlanOpts, ops: &dyn SolidOps, hooks: &mut PlanHooks<'_>) -> R<IfcPlan> {
    let f = open_model(bytes)?;
    let mut geo = open_geo(&f, ops)?;
    let mm = geo.g.length_unit * 1000.0;
    let (levels, of_storey) = levels_of(&f, &mut geo)?;
    let mut lv: Option<usize> = opts.level.as_deref().and_then(|n| levels.iter().position(|l| l.name == n));
    let mut moved = false;
    if lv.is_none()
        && let Some(e) = opts.elevation
    {
        let mut order: Vec<usize> = (0..levels.len()).collect();
        order.sort_by(|&a, &b| {
            let (da, db) = ((levels[a].elevation - e).abs(), (levels[b].elevation - e).abs());
            (da - db).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        lv = order.first().copied();
        moved = opts.level.is_some() && lv.is_some();
    }
    if lv.is_none() && !levels.is_empty() {
        lv = Some(0);
    }
    let lvl = lv.and_then(|i| levels.get(i));
    let floor = lvl.map_or(f64::NEG_INFINITY, |l| l.elevation);
    let next_up = lvl.and_then(|l| levels.iter().find(|x| x.elevation > l.elevation + 1.0));
    let top = next_up.map_or(floor + 3000.0, |l| l.elevation);
    let cut_z = lvl.map_or(0.0, |l| l.elevation) + opts.cut_height;
    let up = parents(&f)?;
    let mut typed_by: HashMap<u64, Id> = HashMap::new();
    for id in f.of_type("IFCRELDEFINESBYTYPE", false) {
        let p = f.params(id).map_err(IfcLinkError::other)?.unwrap_or(&[]);
        if let Some(to) = ref_id(param(p, 5)) {
            for r in ref_ids(param(p, 4)) {
                typed_by.insert(id_key(r), to);
            }
        }
    }
    let kinds = kind_table(f.schema);
    let mut not_drawn: HashSet<String> = HashSet::new();
    for t in NOT_DRAWN {
        not_drawn.extend(f.schema.subtypes(t).iter().map(|s| s.to_string()));
    }
    let ids: Vec<Id> =
        geo.products().map_err(IfcLinkError::other)?.into_iter().filter(|id| !f.ty(*id).is_some_and(|t| not_drawn.contains(t))).collect();

    let mut entities: Vec<PlanEntity> = Vec::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    let mut no_shape: BTreeMap<String, usize> = BTreeMap::new();
    let (mut elements, mut triangles, mut asked) = (0usize, 0.0f64, false);

    let add_paths = |segs: &[f64], layer: &str, cut: bool, entities: &mut Vec<PlanEntity>, used: &mut BTreeSet<String>| {
        for c in chain(segs, WELD_MM) {
            let pts = straighten(&c.pts, c.closed, WELD_MM / 2.0);
            if cut && c.closed && area(&pts).abs() < MIN_AREA_MM2 {
                continue;
            }
            if pts.len() == 2 {
                entities.push(PlanEntity::Line { layer: layer.into(), x1: pts[0][0], y1: pts[0][1], x2: pts[1][0], y2: pts[1][1] });
            } else {
                entities.push(PlanEntity::Poly { layer: layer.into(), pts: fit_arcs(&pts, c.closed), closed: c.closed });
            }
            used.insert(layer.to_string());
        }
    };

    let total = ids.len();
    for (i, &id) in ids.iter().enumerate() {
        if i % PROGRESS_EVERY == 0
            && let Some(cb) = hooks.on_progress.as_mut()
        {
            cb(i, total);
        }
        let storey = storey_of(&f, &up, id);
        if let (Some(l), Some(s)) = (lv, storey)
            && of_storey.get(&id_key(s)).copied() != Some(l)
        {
            continue;
        }
        let cls = f.ty(id).unwrap_or("").to_string();
        let mut meshes: Vec<Piece> = Vec::new();
        match geo.pieces(id) {
            Ok(pieces) => {
                for pc in pieces {
                    let Some(m) = geo.mesh(pc.geom) else { continue };
                    let mx = pc.matrix;
                    let mut p = vec![0.0f64; m.pos.len()];
                    let (mut zmin, mut zmax) = (f64::INFINITY, f64::NEG_INFINITY);
                    for (k, v) in m.pos.as_chunks::<3>().0.iter().enumerate() {
                        let (x, y, z) = (v[0], v[1], v[2]);
                        p[k * 3] = (mx[0] * x + mx[4] * y + mx[8] * z + mx[12]) * mm;
                        p[k * 3 + 1] = (mx[1] * x + mx[5] * y + mx[9] * z + mx[13]) * mm;
                        let pz = (mx[2] * x + mx[6] * y + mx[10] * z + mx[14]) * mm;
                        p[k * 3 + 2] = pz;
                        if pz < zmin {
                            zmin = pz;
                        }
                        if pz > zmax {
                            zmax = pz;
                        }
                    }
                    meshes.push(Piece { p, idx: m.idx.iter().map(|&v| usize::try_from(v).unwrap_or(usize::MAX)).collect(), zmin, zmax });
                }
            }
            Err(e) => {
                geo.g.note(format!("An element could not be drawn: {e}"));
                meshes.clear();
            }
        }
        let name = f.schema.entity(&cls).map_or_else(|| cls.clone(), |e| e.name.to_string());
        if meshes.is_empty() {
            if storey.is_some() {
                *no_shape.entry(name).or_insert(0) += 1;
            }
            continue;
        }
        let zmin = meshes.iter().fold(f64::INFINITY, |a, m| a.min(m.zmin));
        let zmax = meshes.iter().fold(f64::NEG_INFINITY, |a, m| a.max(m.zmax));
        // no level of its own: by its height
        if lv.is_some() && storey.is_none() && !(zmin < top && zmax > floor) {
            continue;
        }
        for m in &meshes {
            triangles += (m.idx.len() / 3) as f64;
        }
        if triangles > BIG_TRIANGLES
            && !asked
            && let Some(cb) = hooks.confirm_big.as_mut()
        {
            asked = true;
            if !cb(triangles) {
                return Err(IfcLinkError { code: Some("ifc.cancel"), message: "cancelled".into() });
            }
        }
        let kind = kinds.get(&cls).copied().unwrap_or("Other");
        let crosses = zmin < cut_z && zmax >= cut_z;
        let under = !crosses && opts.below && zmax < cut_z && zmax > floor - LEVEL_SLACK;
        if !crosses && !under {
            continue;
        }
        let layer = format!("IFC-{kind}{}", if crosses { "" } else { "-below" });
        let before = entities.len();
        let swing = if crosses && kind == "Door" { door_of(&f, &mut geo, id, &typed_by, mm)? } else { None };
        if let Some(sw) = swing {
            entities.push(PlanEntity::Line { layer: layer.clone(), x1: sw.hinge[0], y1: sw.hinge[1], x2: sw.tip[0], y2: sw.tip[1] });
            entities.push(PlanEntity::Arc { layer: layer.clone(), cx: sw.cx, cy: sw.cy, r: sw.r, a0: sw.a0, a1: sw.a1 });
            used.insert(layer);
        } else {
            let mut segs: Vec<f64> = Vec::new();
            // each piece is its own solid
            for m in &meshes {
                segs.clear();
                if crosses {
                    cut_segments(&m.p, &m.idx, cut_z, &mut segs);
                    add_paths(&segs, &layer, true, &mut entities, &mut used);
                } else {
                    edges_from_above(&m.p, &m.idx, &mut segs);
                    add_paths(&segs, &layer, false, &mut entities, &mut used);
                }
            }
        }
        if entities.len() > before {
            elements += 1;
            *by_kind.entry(kind.to_string()).or_insert(0) += 1;
        }
    }
    if let Some(cb) = hooks.on_progress.as_mut() {
        cb(total, total);
    }

    let colors: HashMap<&str, u32> = KINDS.iter().map(|(k, c, _)| (*k, *c)).collect();
    let layers: Vec<PlanLayer> = used
        .iter()
        .map(|name| {
            let under = name.ends_with("-below");
            let base = name.get(4..).unwrap_or("");
            let base = base.strip_suffix("-below").unwrap_or(base);
            PlanLayer { name: name.clone(), color: colors.get(base).copied(), lineweight: if under { 9 } else { 35 } }
        })
        .collect();
    // where the linework is: its corner is the block's base when the person wants it at the picked point
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut see = |x: f64, y: f64| {
        if x < x0 {
            x0 = x;
        }
        if y < y0 {
            y0 = y;
        }
        if x > x1 {
            x1 = x;
        }
        if y > y1 {
            y1 = y;
        }
    };
    for e in &entities {
        match e {
            PlanEntity::Poly { pts, .. } => pts.iter().for_each(|p| see(p.x, p.y)),
            PlanEntity::Line { x1, y1, x2, y2, .. } => {
                see(*x1, *y1);
                see(*x2, *y2);
            }
            PlanEntity::Arc { cx, cy, r, .. } => {
                see(cx - r, cy - r);
                see(cx + r, cy + r);
            }
        }
    }
    let bounds = if entities.is_empty() { None } else { Some(Bounds { x0, y0, x1, y1 }) };
    let mut notes: Vec<(String, u32)> = geo.notes().iter().map(|(s, n)| (s.clone(), *n)).collect();
    notes.sort();
    let report = PlanReport {
        level: lvl.map_or(String::new(), |l| l.name.clone()),
        level_moved: moved,
        elements,
        by_kind,
        no_shape,
        triangles,
        bounds,
        openings: ops.loaded() || f.of_type("IFCRELVOIDSELEMENT", false).is_empty(),
        notes: notes.into_iter().map(|(s, n)| if n > 1 { format!("{s} ({n})") } else { s }).take(20).collect(),
        seconds: 0.0,
    };
    Ok(IfcPlan { entities, layers, insbase: opts.base.unwrap_or((0.0, 0.0)), level_elevation: lvl.map_or(0.0, |l| l.elevation), report })
}

/// The lookups of `doorSwing(f, geo, id, typedBy, layer, mm)`: a door that says it is a single swing -> its leaf and arc.
fn door_of(
    f: &IfcFile<'_>,
    geo: &mut Geometry<'_>,
    id: Id,
    typed_by: &HashMap<u64, Id>,
    mm: f64,
) -> R<Option<cc_cad_geom::ifc_link::DoorSwing>> {
    let type_id = typed_by.get(&id_key(id)).copied();
    let own = f.attr(id, "OperationType").map_err(IfcLinkError::other)?;
    let typed = match type_id {
        Some(t) => f.attr(t, "OperationType").map_err(IfcLinkError::other)?,
        None => None,
    };
    let op = {
        let a = enum_of(typed);
        if a.is_empty() { enum_of(own) } else { a }
    };
    if op != "SINGLE_SWING_LEFT" && op != "SINGLE_SWING_RIGHT" {
        return Ok(None);
    }
    let width = f.attr(id, "OverallWidth").map_err(IfcLinkError::other)?;
    let place = ref_id(f.attr(id, "ObjectPlacement").map_err(IfcLinkError::other)?);
    let (Some(Value::Num(w)), Some(place)) = (width, place) else { return Ok(None) };
    if !(*w > 0.0) {
        return Ok(None);
    }
    let m = geo.g.placement(Some(place), 0).map_err(IfcLinkError::other)?;
    Ok(door_swing(&op, *w, &m, mm))
}
