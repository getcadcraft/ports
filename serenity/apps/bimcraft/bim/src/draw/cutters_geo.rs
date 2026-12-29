//! cutters-model.js, the half that stands on meshes: what the engine draws of an element (`meshesOf`, `worldTris`, `volumeOf`, `worldPoints`), the
//! elements a cutter can cut (`hostsOf` of slab-openings.js, `candidatesOf`, `touchedBy`), the cutter's own solid when it is made from another
//! (`lazySolid`), writing and changing cutters (`addCutter`, `changeCutter`, `removeCutters`) and the sync that makes the openings, projections and
//! booleans again (`syncCutters`, with `makeOpening`, `makeKeep`, `makeProjection`, `wrapMass`, `unwrapMass`, `deduct`, `cutVolumes`, `layersOfHost`).
//!
//! The mesh and boolean engine is `cc_io_ifc::geo` (geo-mesh.js, geo-bool.js) on the manifold port; the JavaScript's `w.api.geometry(mid)` is a
//! fresh [`Geometry`] over the file for each call here.
//!
//! Not ported: `followSleeves` (sleeves-model.js, which stands on the MEP run layout) is not run: a model that holds sleeves refuses with an error
//! (see [`follow_sleeves`]); `addDerivedSync` (a hook list for family-cuts.js) is [`add_derived_sync`], a no-op list holder.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use cc_io_ifc::geo::bool_ops::{BoolOp, ManifoldOps, SolidOps, boolean};
use cc_io_ifc::geo::geometry::Geometry;
use cc_io_ifc::geo::mesh::Mesh;
use cc_io_ifc::model::{Id, id_key};
use serde_json::Value as J;

use crate::api::{JsErr, R};
use crate::draw::cutters_model::{
    CUTTER_OPEN_PSET, CUTTER_PSET, CUTTER_TYPE, MODES, SHAPES, Shape, Spec, check_spec, frame_of, profile_points, pts_text,
};
use crate::draw::cutters_read::{Cutter, CutterOpening, any_element, cutter_frame, free_solid_of, masses_of, read_cutters, source_of};
use crate::draw::cutters_shape::{Prism, Source, prisms_of, slices_of};
use crate::draw::cutters_solid::{Tri, V3, closed_problem};
use crate::draw::levels::read_levels;
use crate::draw::m::{self, V2};
use crate::draw::tr;
use crate::draw::wall_model::read_model_walls;
use crate::draw::writer::{QRow, Row, W, key_err, round_d, round6, row};
use crate::jsv::jnum;
use crate::mep_write::mesh_body_items;
use crate::util::{M4, apply4, inv4, mul4};
use crate::wapi::{JV, P};

pub const MASS_PSET: &str = "CadCraft_SiteMass";
pub const CUTTER_MASS_PSET: &str = "CadCraft_CutterMass";
pub const DEDUCT_PSET: &str = "CadCraft_CutterDeduct";
const QTOS: [&str; 4] = ["Qto_WallBaseQuantities", "Qto_SlabBaseQuantities", "Qto_RoofBaseQuantities", "Qto_CoveringBaseQuantities"];
const MASS_QTO: &str = "Qto_BuildingElementProxyQuantities";
/// m³: less than this is nothing taken out
const TINY: f64 = 1e-7;
const SLACK: f64 = 1.0;
const D2R: f64 = std::f64::consts::PI / 180.0;
/// `JOINABLE`: the kinds of element Keep inside and Add work on (MW.1522); a curved wall takes none.
pub const JOINABLE: [&str; 4] = ["wall", "floor", "drawnfloor", "mass"];

const IDENT: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

thread_local! {
    static NOTES: Cell<u64> = const { Cell::new(0) };
    static DERIVED: RefCell<u32> = const { RefCell::new(0) };
}
/// `addDerivedSync(fn)`: the JavaScript keeps a list of callbacks for family-cuts.js; this port has none to call (it counts the registrations).
pub fn add_derived_sync() {
    DERIVED.with(|d| *d.borrow_mut() += 1);
}

/// `t(key)` on the 0.17.0 catalog, then the earlier ones (the plain `tr::t` does not read the 0.17.0 file: other oracles pin the key text)
fn word(key: &str) -> String {
    match tr::CATALOG_0170.get(key) {
        Some(J::String(s)) => s.clone(),
        _ => tr::t0(key),
    }
}
fn ge<T>(r: Result<T, cc_io_ifc::geo::ctx::GeoErr>) -> R<T> {
    r.map_err(|e| JsErr(e.0.to_string()))
}
fn noteless(w: &mut W<'_>) -> R<()> {
    let _ = w;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------- meshes
/// `meshesOf(w, id)`: the engine's meshes of one element as it is now, each with its matrix in file units.
pub fn meshes_of(w: &mut W<'_>, id: Id) -> R<Vec<(Mesh, M4)>> {
    let ops = ManifoldOps;
    let mut geo = ge(Geometry::new(&w.api.f, &ops))?;
    let pieces = ge(geo.pieces(id))?;
    let out: Vec<(Mesh, M4)> = pieces.iter().filter_map(|p| geo.mesh(p.geom).map(|m| (m.clone(), p.matrix))).collect();
    let n: u32 = geo.notes().values().sum();
    NOTES.with(|c| c.set(c.get() + u64::from(n)));
    Ok(out)
}
/// `noteCount(w)`: the notes the engine has made so far (what could not be drawn)
pub fn note_count() -> u64 {
    NOTES.with(Cell::get)
}
fn det3(m: &M4) -> f64 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[4] * (m[1] * m[10] - m[2] * m[9]) + m[8] * (m[1] * m[6] - m[2] * m[5])
}
/// `worldTris(w, id)`: an element's mesh in the world as triangles (mm), turned outward also when its placement mirrors it.
pub fn world_tris(w: &mut W<'_>, id: Id) -> R<Vec<Tri>> {
    let mm = w.unit_mm;
    let mut out: Vec<Tri> = Vec::new();
    for (mesh, m) in meshes_of(w, id)? {
        let p = &mesh.pos;
        let at = |i: usize| -> V3 {
            let (x, y, z) = (p[3 * i], p[3 * i + 1], p[3 * i + 2]);
            [
                (m[0] * x + m[4] * y + m[8] * z + m[12]) * mm,
                (m[1] * x + m[5] * y + m[9] * z + m[13]) * mm,
                (m[2] * x + m[6] * y + m[10] * z + m[14]) * mm,
            ]
        };
        let det = det3(&m);
        let mut t = 0;
        while t + 2 < mesh.idx.len() {
            let tri = [at(mesh.idx[t] as usize), at(mesh.idx[t + 1] as usize), at(mesh.idx[t + 2] as usize)];
            out.push(if det < 0.0 { [tri[0], tri[2], tri[1]] } else { tri });
            t += 3;
        }
    }
    Ok(out)
}
/// `volumeOf(w, id)`: the element's volume (m³) on the engine's own mesh, or None.
pub fn volume_of(w: &mut W<'_>, id: Id) -> R<Option<f64>> {
    let list = meshes_of(w, id)?;
    let k = (w.unit_mm / 1000.0).powi(3);
    if list.is_empty() {
        return Ok(Some(0.0));
    }
    let mut v = 0.0;
    for (mesh, m) in &list {
        v += (mesh.volume() * det3(m)).abs() * k;
    }
    Ok(if v.is_finite() { Some(v) } else { None })
}
/// `worldPoints(w, id)`: the corners of the element's mesh in the world (mm).
pub fn world_points(w: &mut W<'_>, id: Id) -> R<Vec<V3>> {
    let mm = w.unit_mm;
    let mut out = Vec::new();
    for (mesh, m) in meshes_of(w, id)? {
        let p = &mesh.pos;
        let mut i = 0;
        while i + 2 < p.len() {
            out.push([
                (m[0] * p[i] + m[4] * p[i + 1] + m[8] * p[i + 2] + m[12]) * mm,
                (m[1] * p[i] + m[5] * p[i + 1] + m[9] * p[i + 2] + m[13]) * mm,
                (m[2] * p[i] + m[6] * p[i + 1] + m[10] * p[i + 2] + m[14]) * mm,
            ]);
            i += 3;
        }
    }
    Ok(out)
}
/// `boxOfElement(w, id)`: the box of the element's mesh in the world (mm): [lo, hi], or None.
pub fn box_of_element(w: &mut W<'_>, id: Id) -> R<Option<(V3, V3)>> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in world_points(w, id)? {
        for k in 0..3 {
            if p[k] < lo[k] {
                lo[k] = p[k];
            }
            if p[k] > hi[k] {
                hi[k] = p[k];
            }
        }
    }
    Ok(if lo[0] <= hi[0] { Some((lo, hi)) } else { None })
}
/// `boxTris([x0, y0, z0, x1, y1, z1])`
pub fn box_tris(b: [f64; 6]) -> Vec<Tri> {
    let [x0, y0, z0, x1, y1, z1] = b;
    let p = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]]
        .iter()
        .map(|f| [p[f[0]], p[f[1]], p[f[2]]])
        .collect()
}
/// `boxOfTris(tris)`: [x0, y0, z0, x1, y1, z1]
pub fn box_of_tris(tris: &[Tri]) -> [f64; 6] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for t in tris {
        for p in t {
            for k in 0..3 {
                if p[k] < b[k] {
                    b[k] = p[k];
                }
                if p[k] > b[k + 3] {
                    b[k + 3] = p[k];
                }
            }
        }
    }
    b
}
/// `meshOfTris(tris)`: triangles as a mesh (every corner its own vertex).
pub fn mesh_of_tris(tris: &[Tri]) -> Mesh {
    let mut m = Mesh::new();
    for t in tris {
        let b = m.vertex_count() as u32;
        for p in t {
            m.vertex(p, &[0.0, 0.0, 1.0]);
        }
        m.idx.extend_from_slice(&[b, b + 1, b + 2]);
    }
    m
}
pub fn bnd(m: &Mesh) -> Option<(V3, V3)> {
    m.bounds()
}
pub fn bool_(op: &str, a: &Mesh, b: &Mesh) -> Option<Mesh> {
    boolean(&ManifoldOps, BoolOp::from_enum(op), a, b, None)
}
pub fn has_manifold() -> bool {
    ManifoldOps.loaded()
}

// ---------------------------------------------------------------------------------------------------------------- the cutter's own solid
/// What `c.solid` and `c.mesh` give (read when first asked): the source element, its problem ('' | 'missing' | 'open' | 'empty') and its
/// triangles in the cutter's own axes (its level's); a missing source shows the box it last filled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolidInfo {
    pub id: Option<Id>,
    pub name: String,
    pub problem: String,
    pub mesh: Vec<Tri>,
}
/// `lazySolid(w, c)`, read now (for a cutter whose shape is not "solid" it is empty)
pub fn lazy_solid(w: &mut W<'_>, c: &Cutter) -> R<SolidInfo> {
    if c.shape != "solid" {
        return Ok(SolidInfo::default());
    }
    if !c.derived.is_empty() {
        // MW.1647: a family's void: the element it came from and the mesh kept with it
        let mut v: Vec<f64> = Vec::new();
        if let Some(ps) = w.read_pset(c.id, CUTTER_PSET)?
            && let Some(m) = ps.get("Mesh")
        {
            let txt = if m.truthy() { m.string() } else { "[]".into() };
            if let Ok(J::Array(a)) = serde_json::from_str::<J>(&txt) {
                v = a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
            }
        }
        let mut mesh: Vec<Tri> = Vec::new();
        let mut i = 0;
        while i + 9 <= v.len() {
            mesh.push([[v[i], v[i + 1], v[i + 2]], [v[i + 3], v[i + 4], v[i + 5]], [v[i + 6], v[i + 7], v[i + 8]]]);
            i += 9;
        }
        let id = any_element(w, &c.derived)?;
        return Ok(SolidInfo { id, name: c.name.clone(), problem: if mesh.is_empty() { "empty".into() } else { String::new() }, mesh });
    }
    let src = if c.of_solid.is_empty() { source_of(w, &c.source)?.map(|(i, _, n)| (i, n)) } else { free_solid_of(w, &c.source)? };
    let mut mesh: Vec<Tri> = Vec::new();
    let mut problem = "missing".to_string();
    if let Some((id, _)) = &src {
        let inv = match w.by_guid(&c.storey)? {
            Some(st) => inv4(&w.storey_world(st)?),
            None => None,
        };
        if let Some(i) = inv {
            mesh = world_tris(w, *id)?.iter().map(|t| t.map(|p| apply4(&i, p[0], p[1], p[2]))).collect();
        }
        problem = closed_problem(&mesh).to_string();
    }
    if src.is_none()
        && let Some(b) = &c.last_box
        && b.len() >= 6
    {
        mesh = box_tris([b[0], b[1], b[2], b[3], b[4], b[5]]);
    }
    Ok(SolidInfo { id: src.as_ref().map(|s| s.0), name: src.map(|s| s.1).unwrap_or_default(), problem, mesh })
}

/// The cutter as the shape code reads it.
pub fn shape_of(c: &Cutter) -> Shape {
    Shape { shape: c.shape.clone(), width: c.width, depth: c.depth, height: c.height, diameter: c.diameter, points: c.points.clone() }
}
fn source_in(c: &Cutter, s: &SolidInfo) -> Source {
    Source { shape: shape_of(c), mesh: s.mesh.clone(), problem: s.problem.clone() }
}
/// `cornersOf(c, M)` including a solid made from another
pub fn corners_of(c: &Cutter, s: &SolidInfo, mat: &M4) -> Vec<V3> {
    if c.shape == "solid" {
        if s.mesh.is_empty() {
            return Vec::new();
        }
        let [x0, y0, z0, x1, y1, z1] = box_of_tris(&s.mesh);
        let mut out = Vec::new();
        for x in [x0, x1] {
            for y in [y0, y1] {
                for z in [z0, z1] {
                    out.push(apply4(mat, x, y, z));
                }
            }
        }
        return out;
    }
    crate::draw::cutters_model::corners_of(&shape_of(c), mat)
}

// ---------------------------------------------------------------------------------------------------------------- hosts
/// One element a cutter or a shaft can cut (`hostsOf`): a derived floor or ceiling, a drawn floor or a roof.
#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    pub id: Id,
    pub guid: String,
    pub kind: &'static str,
    pub storey: Id,
    pub host_storey: Option<Id>,
    pub z0: f64,
    pub z1: f64,
    pub thickness: f64,
    pub poly: Vec<V2>,
    pub holes: Vec<Vec<V2>>,
    pub lp: Option<Id>,
    pub z_rel: [f64; 2],
    pub frame: Option<Id>,
    /// (id, plan outline, cos of the pitch)
    pub targets: Vec<(Id, Option<Vec<V2>>, f64)>,
}
fn lp_of(w: &mut W<'_>, id: Id) -> R<Option<Id>> {
    Ok(w.line(id)?.and_then(|l| l.a("ObjectPlacement").href()))
}
/// `hostsOf(w)` of slab-openings.js
pub fn hosts_of(w: &mut W<'_>) -> R<Vec<Host>> {
    use crate::draw::slabs::{read_derived, storey_loops};
    let levels = read_levels(w)?;
    let lv: HashMap<u64, &crate::draw::levels::Level> = levels.iter().map(|l| (id_key(l.id), l)).collect();
    let d = read_derived(w)?;
    let mut out: Vec<Host> = Vec::new();
    let mut loops: HashMap<u64, crate::draw::slabs::StoreyLoops> = HashMap::new();
    macro_rules! loops_of {
        ($st:expr) => {{
            let k = id_key($st);
            if !loops.contains_key(&k) {
                let l = storey_loops(w, $st)?;
                loops.insert(k, l);
            }
            loops.get(&k).cloned().unwrap_or_default()
        }};
    }
    for f in &d.floors {
        let Some(st) = f.storey else { continue };
        let Some(l) = lv.get(&id_key(st)) else { continue };
        let sl = loops_of!(st);
        let found = if f.mode == "building" {
            crate::draw::rooms::loop_at(&sl.loops.outlines, f.seed).map(|o| (o.poly.clone(), Vec::new()))
        } else {
            crate::draw::rooms::loop_at(&sl.loops.rooms, f.seed).map(|o| (o.poly.clone(), o.holes.clone()))
        };
        let Some((poly, holes)) = found else { continue };
        out.push(Host {
            id: f.id,
            guid: f.guid.clone(),
            kind: "floor",
            storey: st,
            host_storey: None,
            z0: l.elevation + f.offset - f.thickness,
            z1: l.elevation + f.offset,
            thickness: f.thickness,
            poly,
            holes,
            lp: lp_of(w, f.id)?,
            z_rel: [f.offset - f.thickness, f.offset],
            frame: None,
            targets: vec![(f.id, None, 1.0)],
        });
    }
    for c in &d.ceilings {
        let Some(st) = c.storey else { continue };
        let Some(l) = lv.get(&id_key(st)) else { continue };
        let sl = loops_of!(st);
        let found = if c.mode == "outline" {
            match &c.points {
                Some(p) if p.len() >= 3 => Some((p.clone(), Vec::new())),
                _ => None,
            }
        } else if c.mode == "building" {
            crate::draw::rooms::loop_at(&sl.loops.outlines, c.seed).map(|o| (o.poly.clone(), Vec::new()))
        } else {
            crate::draw::rooms::loop_at(&sl.loops.rooms, c.seed).map(|o| (o.poly.clone(), o.holes.clone()))
        };
        let Some((poly, holes)) = found else { continue };
        out.push(Host {
            id: c.id,
            guid: c.guid.clone(),
            kind: "ceiling",
            storey: st,
            host_storey: None,
            z0: l.elevation + c.height,
            z1: l.elevation + c.height + c.thickness,
            thickness: c.thickness,
            poly,
            holes,
            lp: lp_of(w, c.id)?,
            z_rel: [c.height, c.height + c.thickness],
            frame: None,
            targets: vec![(c.id, None, 1.0)],
        });
    }
    for f in crate::model_floors::read_drawn_floors(w, None)? {
        let Some(st) = f.storey else { continue };
        let Some(l) = lv.get(&id_key(st)) else { continue };
        out.push(Host {
            id: f.id,
            guid: f.guid.clone(),
            kind: "drawnfloor",
            storey: st,
            host_storey: None,
            z0: l.elevation + f.offset - f.thickness,
            z1: l.elevation + f.offset,
            thickness: f.thickness,
            poly: f.points.clone(),
            holes: f.openings.iter().map(|o| o.points.clone()).collect(),
            lp: lp_of(w, f.id)?,
            z_rel: [f.offset - f.thickness, f.offset],
            frame: None,
            targets: vec![(f.id, None, 1.0)],
        });
    }
    out.extend(roof_hosts(w, &d.roofs, &levels, &lv, &mut loops)?);
    Ok(out)
}
fn roof_hosts(
    w: &mut W<'_>,
    roofs: &[crate::draw::roof::Roof],
    levels: &[crate::draw::levels::Level],
    lv: &HashMap<u64, &crate::draw::levels::Level>,
    loops: &mut HashMap<u64, crate::draw::slabs::StoreyLoops>,
) -> R<Vec<Host>> {
    use crate::draw::roof::{edge_kinds, roof_defaults, roof_geometry};
    use crate::draw::roof_outline::{LoopOut, RoofIn, roof_outline};
    let mut out = Vec::new();
    const PROUD: f64 = 10.0;
    for r in roofs {
        let Some(wl) = levels.iter().find(|l| l.guid.as_deref() == Some(r.walls.as_str())) else { continue };
        let Some(rs) = r.storey else { continue };
        let Some(host) = lv.get(&id_key(rs)) else { continue };
        let k = id_key(wl.id);
        if !loops.contains_key(&k) {
            let l = crate::draw::slabs::storey_loops(w, wl.id)?;
            loops.insert(k, l);
        }
        let sl = loops.get(&k).cloned().unwrap_or_default();
        let outs: Vec<LoopOut> = sl
            .loops
            .outlines
            .iter()
            .map(|o| LoopOut { poly: o.poly.clone(), holes: Vec::new(), area: o.area, perimeter: o.perimeter })
            .collect();
        // MW.1654: the roof's own outline (`roofPoints`)
        let own: Option<Vec<V2>> = match w.read_pset(r.id, "CadCraft_Roof")? {
            Some(ps) => {
                let um = w.unit_mm;
                let p: Vec<V2> =
                    crate::draw::cutters_model::pts_of(&ps.get("Points").filter(|v| v.truthy()).map(P::string).unwrap_or_default())
                        .into_iter()
                        .map(|q| [q[0] * um, q[1] * um])
                        .collect();
                if p.len() >= 3 { Some(p) } else { None }
            }
            None => None,
        };
        let rin = RoofIn { seed: r.seed, points: own, ..RoofIn::default() };
        let Some(o) = roof_outline(&rin, &outs) else { continue };
        let top = sl.walls.iter().fold(0.0f64, |mx, x| m::max(mx, x.base_offset + x.height));
        let top = if top != 0.0 { top } else { wl.height };
        let kinds = edge_kinds(&o.poly, &sl.walls, &r.set());
        let d = roof_defaults();
        let plate = if r.plate.is_finite() && r.plate > 0.0 { r.plate } else { top };
        let Ok(plan) = roof_geometry(&o.poly, &kinds, r.thickness, plate, r.fascia, d.fascia_t, r.soffit) else { continue };
        if plan.faces.is_empty() {
            continue;
        }
        let faces: Vec<(Id, Option<Vec<V2>>, f64)> = plan
            .faces
            .iter()
            .enumerate()
            .filter_map(|(i, f)| r.parts.get(i).map(|id| (*id, Some(f.f.poly.clone()), m::cos(f.pitch * D2R))))
            .collect();
        let xs: Vec<f64> = plan.eave.iter().map(|p| p[0]).collect();
        let ys: Vec<f64> = plan.eave.iter().map(|p| p[1]).collect();
        let span = m::hypot(
            m::max_of(xs.iter().copied()) - m::min_of(xs.iter().copied()),
            m::max_of(ys.iter().copied()) - m::min_of(ys.iter().copied()),
        );
        let low = m::min_of(plan.faces.iter().map(|f| f.f.start));
        let steep = m::max_of(plan.faces.iter().map(|f| m::tan(f.pitch * D2R)));
        let z_low = low - PROUD;
        let z_high = low + span / 2.0 * steep + r.thickness * 3.0 + PROUD;
        out.push(Host {
            id: r.id,
            guid: r.guid.clone(),
            kind: "roof",
            storey: wl.id,
            host_storey: Some(rs),
            z0: wl.elevation + z_low,
            z1: wl.elevation + z_high,
            thickness: r.thickness,
            poly: plan.eave.clone(),
            holes: Vec::new(),
            lp: lp_of(w, r.id)?,
            z_rel: [wl.elevation + z_low - host.elevation, wl.elevation + z_high - host.elevation],
            frame: Some(rs),
            targets: faces,
        });
    }
    Ok(out)
}

/// One thing a cutting solid can cut (`candidatesOf`): `id` the element voided, `guid` the one a picked set names, `own` its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Cand {
    pub id: Id,
    pub guid: String,
    pub own: String,
    pub kind: String,
    pub lp: Id,
    pub curved: bool,
}
fn guid_of(w: &mut W<'_>, id: Id) -> R<String> {
    Ok(w.line(id)?.map(|l| l.a("GlobalId").text_or_empty()).unwrap_or_default())
}
/// `candidatesOf(w)`
pub fn candidates_of(w: &mut W<'_>) -> R<Vec<Cand>> {
    let mut out: Vec<Cand> = Vec::new();
    for wall in read_model_walls(w, None)? {
        out.push(Cand {
            id: wall.base.id,
            guid: wall.base.guid.clone(),
            own: wall.base.guid.clone(),
            kind: "wall".into(),
            lp: wall.base.lp,
            curved: wall.bulge != 0.0 && !wall.bulge.is_nan(),
        });
    }
    for h in hosts_of(w)? {
        if h.kind == "roof" {
            for tg in &h.targets {
                if let Some(lp) = lp_of(w, tg.0)? {
                    out.push(Cand { id: tg.0, guid: h.guid.clone(), own: guid_of(w, tg.0)?, kind: "roof".into(), lp, curved: false });
                }
            }
        } else if let Some(lp) = h.lp {
            out.push(Cand { id: h.id, guid: h.guid.clone(), own: h.guid.clone(), kind: h.kind.into(), lp, curved: false });
        }
    }
    // any other slab, roof, ceiling or wall that has a shape (a roof plane, a floor or wall another program wrote); stairs and ramps are left out
    let mut have: HashSet<u64> = out.iter().map(|x| id_key(x.id)).collect();
    let mut parent: HashMap<u64, Id> = HashMap::new();
    for rid in w.ids("IFCRELAGGREGATES") {
        let r = w.must(rid)?;
        if let Some(p) = r.a("RelatingObject").href() {
            for h in r.a("RelatedObjects").hrefs() {
                parent.insert(id_key(h), p);
            }
        }
    }
    let mut stairs: HashSet<u64> = HashSet::new();
    for c in ["IFCSTAIR", "IFCSTAIRFLIGHT", "IFCRAMP", "IFCRAMPFLIGHT"] {
        stairs.extend(w.ids(c).into_iter().map(id_key));
    }
    let roofs: HashSet<u64> = w.ids("IFCROOF").into_iter().map(id_key).collect();
    for (cls, kind) in
        [("IFCSLAB", "floor"), ("IFCROOF", "roof"), ("IFCCOVERING", "ceiling"), ("IFCWALL", "wall"), ("IFCWALLSTANDARDCASE", "wall")]
    {
        for id in w.ids(cls) {
            let up = parent.get(&id_key(id)).copied();
            if have.contains(&id_key(id)) || up.is_some_and(|p| stairs.contains(&id_key(p))) {
                continue;
            }
            let l = w.must(id)?;
            let (Some(_), Some(lp)) = (l.a("Representation").href(), l.a("ObjectPlacement").href()) else { continue };
            let own = l.a("GlobalId").text_or_empty();
            let part = up.is_some_and(|p| roofs.contains(&id_key(p)));
            have.insert(id_key(id));
            let guid = match (part, up) {
                (true, Some(p)) => guid_of(w, p)?,
                _ => own.clone(),
            };
            out.push(Cand { id, guid, own, kind: if part { "roof".into() } else { kind.into() }, lp, curved: false });
        }
    }
    for (id, guid) in masses_of(w)? {
        if let Some(lp) = lp_of(w, id)? {
            out.push(Cand { id, guid: guid.clone(), own: guid, kind: "mass".into(), lp, curved: false });
        }
    }
    // MW.1658: beams, columns and free Solids (a solid marked as a cut is a tool, never cut itself)
    let mut listed: HashSet<u64> = out.iter().map(|x| id_key(x.id)).collect();
    for (cls, kind) in [
        ("IFCBEAM", "beam"),
        ("IFCCOLUMN", "column"),
        ("IFCBUILDINGELEMENTPROXY", "solid"),
        ("IFCFURNITURE", "solid"),
        ("IFCFURNISHINGELEMENT", "solid"),
        ("IFCMEMBER", "solid"),
        ("IFCPLATE", "solid"),
        ("IFCFOOTING", "solid"),
    ] {
        for id in w.ids(cls) {
            if listed.contains(&id_key(id)) {
                continue;
            }
            let ps = w.read_pset(id, "CadCraft_Solid")?;
            if kind == "solid" && ps.is_none() {
                continue;
            }
            if ps.as_ref().is_some_and(|p| p.get("Cut").is_some_and(|c| c.as_str().as_deref() == Some("yes"))) {
                continue;
            }
            let l = w.must(id)?;
            let (Some(_), Some(lp)) = (l.a("Representation").href(), l.a("ObjectPlacement").href()) else { continue };
            listed.insert(id_key(id));
            let g = l.a("GlobalId").text_or_empty();
            out.push(Cand {
                id,
                guid: g.clone(),
                own: g,
                kind: if ps.is_some() { "solid".into() } else { kind.into() },
                lp,
                curved: false,
            });
        }
    }
    Ok(out)
}
/// `touchedBy(w, c, cands, boxes)`: the elements the solid touches now (a box test; what takes nothing out is let go again by `syncCutters`).
pub fn touched_by(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, cands: &[Cand], boxes: &mut HashMap<u64, Option<(V3, V3)>>) -> R<Vec<Cand>> {
    if c.shape == "solid" && !s.problem.is_empty() {
        return Ok(Vec::new());
    }
    let mat = cutter_frame(w, &c.storey, c.origin, c.angles)?;
    let p = corners_of(c, s, &mat);
    let lo: Vec<f64> = (0..3).map(|k| m::min_of(p.iter().map(|q| q[k]))).collect();
    let hi: Vec<f64> = (0..3).map(|k| m::max_of(p.iter().map(|q| q[k]))).collect();
    let mut out = Vec::new();
    for e in cands {
        if c.shape == "solid" && (e.guid == c.source || e.own == c.source) {
            continue; // a solid never cuts itself
        }
        if let Some(t) = &c.targets
            && !t.contains(&e.guid)
        {
            continue;
        }
        if c.mode == "keep" && e.kind != "mass" && c.targets.is_some() {
            out.push(e.clone()); // ticked: told when nothing would be left
            continue;
        }
        let k = id_key(e.id);
        if !boxes.contains_key(&k) {
            let b = box_of_element(w, e.id)?;
            boxes.insert(k, b);
        }
        let Some((blo, bhi)) = boxes.get(&k).copied().flatten() else { continue };
        if (0..3).all(|k| lo[k] <= bhi[k] + SLACK && hi[k] >= blo[k] - SLACK) {
            out.push(e.clone());
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------- writing cutters
fn rows_of(w: &W<'_>, c: &Cutter) -> Vec<Row> {
    let lm = |k: &str, mm: f64| row(k, "IFCLENGTHMEASURE", P::Num(round_d(w.u(mm), 6)));
    let u3 = c.origin.iter().map(|x| crate::js::num_str(round_d(w.u(*x), 6))).collect::<Vec<_>>().join(",");
    let pts: Vec<[f64; 2]> = c.points.iter().map(|q| [w.u(q[0]), w.u(q[1])]).collect();
    let mut r = vec![
        row("Shape", "IFCLABEL", P::s(&c.shape)),
        lm("Width", if c.width.is_nan() { 0.0 } else { c.width }),
        lm("Depth", if c.depth.is_nan() { 0.0 } else { c.depth }),
        lm("Height", c.height),
        lm("Diameter", if c.diameter.is_nan() { 0.0 } else { c.diameter }),
        row("Points", "IFCTEXT", P::s(&pts_text(&pts))),
        row("Storey", "IFCIDENTIFIER", P::s(&c.storey)),
        row("Origin", "IFCTEXT", P::s(&u3)),
        row("Angles", "IFCTEXT", P::s(&c.angles.iter().map(|a| crate::js::num_str(round_d(*a, 6))).collect::<Vec<_>>().join(","))),
        row("Targets", "IFCTEXT", P::s(&c.targets.as_ref().map_or_else(|| "all".to_string(), |t| t.join(",")))),
        row("Mode", "IFCLABEL", P::s(if c.mode.is_empty() { "cut" } else { &c.mode })),
    ];
    if c.shape == "solid" {
        r.push(row("Source", "IFCIDENTIFIER", P::s(&c.source)));
    }
    if !c.of_solid.is_empty() {
        r.push(row("OfSolid", "IFCIDENTIFIER", P::s(&c.of_solid)));
    }
    let layer_int = c.layer.filter(|l| l.fract() == 0.0 && l.is_finite());
    if c.mode == "add" || layer_int.is_some() {
        r.push(row("Layer", "IFCLABEL", P::s(&layer_int.map_or(String::new(), crate::js::num_str))));
    }
    r
}
/// What `addCutter(w, spec)` is given (lengths in mm, angles in degrees).
#[derive(Clone, Debug, Default)]
pub struct CutterSpec {
    pub shape: Option<String>,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub diameter: f64,
    pub points: Vec<[f64; 2]>,
    pub storey: String,
    pub origin: Option<[f64; 3]>,
    pub angles: Option<[f64; 3]>,
    pub targets: Option<Vec<String>>,
    pub name: Option<String>,
    pub guid: Option<String>,
    pub source: String,
    pub of_solid: String,
    pub layer: Option<f64>,
    pub mode: Option<String>,
}
fn check_of(spec: &CutterSpec) -> R<(String, Vec<[f64; 2]>)> {
    check_spec(&Spec {
        shape: spec.shape.clone(),
        source: !spec.source.is_empty(),
        width: spec.width,
        depth: spec.depth,
        height: spec.height,
        diameter: spec.diameter,
        points: spec.points.clone(),
    })
}
fn num0(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}
/// `addCutter(w, spec)` → (id, guid)
pub fn add_cutter(w: &mut W<'_>, spec: &CutterSpec) -> R<(Id, String)> {
    let (shape, pts) = check_of(spec)?;
    if !read_levels(w)?.iter().any(|l| l.guid.as_deref() == Some(spec.storey.as_str())) {
        return Err(key_err("model.err.nolevel"));
    }
    if shape == "solid" {
        let src =
            if spec.of_solid.is_empty() { source_of(w, &spec.source)?.map(|s| s.0) } else { free_solid_of(w, &spec.source)?.map(|s| s.0) };
        let Some(src) = src else { return Err(key_err("model.err.cutter.source")) };
        if !closed_problem(&world_tris(w, src)?).is_empty() {
            return Err(key_err("model.err.cutter.open"));
        }
    }
    let guid_s = match &spec.guid {
        Some(g) if !g.is_empty() => g.clone(),
        _ => w.guid().val().string(),
    };
    let g = JV::s(&guid_s);
    let name = match &spec.name {
        Some(n) if !crate::js::trim(n).is_empty() => crate::js::trim(n).to_string(),
        _ => word("model.cutter"),
    };
    let oh = w.owner_history();
    let nm = w.l(&name);
    let ty = w.l(CUTTER_TYPE);
    let id = w.make("IFCGROUP", vec![g, oh, nm, JV::Null, ty])?;
    let c = Cutter {
        id,
        guid: guid_s.clone(),
        name,
        shape: shape.clone(),
        width: num0(spec.width),
        depth: num0(spec.depth),
        height: spec.height,
        diameter: num0(spec.diameter),
        points: pts,
        storey: spec.storey.clone(),
        origin: spec.origin.unwrap_or([0.0; 3]),
        angles: spec.angles.unwrap_or([0.0; 3]),
        targets: spec.targets.clone().filter(|t| !t.is_empty()),
        openings: Vec::new(),
        rel: None,
        failed: Vec::new(),
        source: if shape == "solid" { spec.source.clone() } else { String::new() },
        of_solid: if shape == "solid" { spec.of_solid.clone() } else { String::new() },
        derived: String::new(),
        layer: spec.layer.filter(|l| l.fract() == 0.0 && l.is_finite()),
        last_box: None,
        mode: spec.mode.clone().filter(|m| MODES.contains(&m.as_str())).unwrap_or_else(|| "cut".into()),
        mass_changes: Vec::new(),
    };
    let rows = rows_of(w, &c);
    w.upsert_pset(id, CUTTER_PSET, &rows)?;
    Ok((id, guid_s))
}
/// What `changeCutter(w, guid, ch)` may be given.
#[derive(Clone, Debug, Default)]
pub struct CutterChange {
    pub width: Option<f64>,
    pub depth: Option<f64>,
    pub height: Option<f64>,
    pub diameter: Option<f64>,
    pub mode: Option<String>,
    /// `Some(None)`: `layer` given but not an integer
    pub layer: Option<Option<f64>>,
    pub points: Option<Vec<[f64; 2]>>,
    pub shape: Option<String>,
    pub storey: Option<String>,
    pub origin: Option<[f64; 3]>,
    pub angles: Option<[f64; 3]>,
    /// `Some(None)`: 'all'
    pub targets: Option<Option<Vec<String>>>,
    pub name: Option<String>,
    pub move_by: Option<[f64; 3]>,
    pub turn_by: Option<f64>,
}
/// `changeCutter(w, guid, ch)` → the cutter as it was
pub fn change_cutter(w: &mut W<'_>, guid: &str, ch: &CutterChange) -> R<Cutter> {
    let Some(cur) = read_cutters(w)?.into_iter().find(|x| x.guid == guid) else { return Err(key_err("model.err.gone")) };
    let mut n = cur.clone();
    for (k, v) in [("width", ch.width), ("depth", ch.depth), ("height", ch.height), ("diameter", ch.diameter)] {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            match k {
                "width" => n.width = v,
                "depth" => n.depth = v,
                "height" => n.height = v,
                _ => n.diameter = v,
            }
        }
    }
    if let Some(m) = &ch.mode
        && MODES.contains(&m.as_str())
    {
        n.mode = m.clone();
    }
    if let Some(l) = &ch.layer {
        n.layer = l.filter(|l| l.fract() == 0.0 && l.is_finite());
    }
    if let Some(p) = &ch.points {
        n.points = p.clone();
    }
    if cur.shape == "solid" {
        let s = lazy_solid(w, &cur)?;
        move_source(w, &cur, &s, ch)?;
    } else if let Some(s) = &ch.shape
        && SHAPES.contains(&s.as_str())
        && s != "solid"
    {
        n.shape = s.clone();
    }
    if let Some(s) = &ch.storey
        && !s.is_empty()
    {
        n.storey = s.clone();
    }
    if let Some(o) = ch.origin {
        n.origin = o;
    }
    if let Some(a) = ch.angles {
        n.angles = a;
    }
    if let Some(t) = &ch.targets {
        n.targets = t.clone().filter(|t| !t.is_empty());
    }
    let (_, pts) = check_of(&CutterSpec {
        shape: Some(n.shape.clone()),
        width: n.width,
        depth: n.depth,
        height: n.height,
        diameter: n.diameter,
        points: n.points.clone(),
        source: n.source.clone(),
        ..CutterSpec::default()
    })?;
    n.points = pts;
    let rows = rows_of(w, &n);
    w.upsert_pset(cur.id, CUTTER_PSET, &rows)?;
    if let Some(nm) = &ch.name
        && !crate::js::trim(nm).is_empty()
    {
        let mut l = w.touch(cur.id)?;
        let lab = w.l(crate::js::trim(nm));
        l.set("Name", lab);
        w.write(&mut l)?;
    }
    Ok(cur)
}
/// Move and turn of a cutter made from a solid act on that solid: `moveBy` [x, y, z] mm and `turnBy` degrees (about the upright through the middle
/// of the solid), both in the axes of the cutter's level.
fn move_source(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, ch: &CutterChange) -> R<()> {
    let by = ch.move_by.unwrap_or([0.0; 3]);
    let turn = match ch.turn_by {
        Some(t) if !t.is_nan() => t,
        _ => 0.0,
    };
    if !by.iter().any(|v| v.abs() > 1e-6) && turn.abs() < 1e-9 {
        return Ok(());
    }
    let Some(sid) = s.id else { return Err(key_err("model.err.cutter.source")) };
    crate::pin_core::pin_guard(w, sid)?;
    let lpid = lp_of(w, sid)?.ok_or_else(|| JsErr("TypeError: ObjectPlacement".into()))?;
    let mut lp = w.touch(lpid)?;
    let old = lp.a("RelativePlacement").href();
    let um = w.unit_mm;
    let mut world_of = |w: &mut W<'_>, p: Id| -> R<M4> {
        let mut h = w.api.world(p)?;
        h[12] *= um;
        h[13] *= um;
        h[14] *= um;
        Ok(h)
    };
    let st = w.by_guid(&c.storey)?.ok_or_else(|| key_err("model.err.nolevel"))?;
    let sw = w.storey_world(st)?;
    let b = box_of_tris(&s.mesh);
    let mid = apply4(&sw, (b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, 0.0);
    let mv: Vec<f64> = (0..3).map(|k| sw[k] * by[0] + sw[4 + k] * by[1] + sw[8 + k] * by[2]).collect();
    let t = mul4(&frame_of([mid[0] + mv[0], mid[1] + mv[1], mv[2]], [0.0, 0.0, turn]), &frame_of([-mid[0], -mid[1], 0.0], [0.0, 0.0, 0.0]));
    let next = mul4(&t, &world_of(w, lpid)?);
    let rel_to = lp.a("PlacementRelTo").href();
    let local = match rel_to {
        Some(r) => {
            let wr = world_of(w, r)?;
            mul4(&crate::draw::writer::inv4j(&wr)?, &next)
        }
        None => next,
    };
    let fr = w.axis_frame([local[12], local[13], local[14]], [local[8], local[9], local[10]], [local[0], local[1], local[2]])?;
    lp.set("RelativePlacement", JV::H(fr));
    w.write(&mut lp)?;
    if let Some(o) = old {
        w.drop_tree(o)?;
    }
    Ok(())
}
/// `removeCutters(w, guids)` → how many
pub fn remove_cutters(w: &mut W<'_>, guids: &[String]) -> R<usize> {
    let list: Vec<Cutter> = read_cutters(w)?.into_iter().filter(|c| guids.contains(&c.guid)).collect();
    let mut hosts: Vec<Id> = Vec::new();
    for c in &list {
        for o in &c.openings {
            if let Some(h) = o.host
                && !hosts.iter().any(|x| id_key(*x) == id_key(h))
            {
                hosts.push(h);
            }
        }
    }
    for c in &list {
        let mut ids: Vec<Id> = c.openings.iter().map(|o| o.id).collect();
        ids.push(c.id);
        w.drop_product(&ids)?;
    }
    for id in hosts {
        deduct(w, id, 0.0, 0.0, 0.0)?; // what stays cut is taken off again by syncCutters
    }
    Ok(list.len())
}

// ---------------------------------------------------------------------------------------------------------------- openings, keeps, projections
fn profile_of(w: &mut W<'_>, c: &Cutter) -> R<Id> {
    if c.shape == "cylinder" {
        let r = round_d(w.u(c.diameter / 2.0), 6);
        return w.make("IFCCIRCLEPROFILEDEF", vec![JV::s("AREA"), JV::Null, JV::Null, JV::Num(r)]);
    }
    let pts = profile_points(&shape_of(c));
    w.profile(&pts, None)
}
/// `solidBody(w, c, R)`: the source's mesh as items of a body in the axes R leads into (positions in mm, indices)
fn solid_body(w: &mut W<'_>, s: &SolidInfo, r: &M4) -> R<crate::mep_write::BodyItems> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut positions: Vec<f64> = Vec::new();
    let mut indices: Vec<usize> = Vec::new();
    for t in &s.mesh {
        let ix: Vec<usize> = t
            .iter()
            .map(|p| {
                let q = apply4(r, p[0], p[1], p[2]);
                let k = q.iter().map(|v| crate::js::num_str(m::round(v * 100.0))).collect::<Vec<_>>().join(",");
                *at.entry(k).or_insert_with(|| {
                    let i = positions.len() / 3;
                    positions.extend_from_slice(&q);
                    i
                })
            })
            .collect();
        if ix[0] != ix[1] && ix[1] != ix[2] && ix[0] != ix[2] {
            indices.extend_from_slice(&ix);
        }
    }
    mesh_body_items(w, &positions, &indices)
}
/// `relativeFrame(w, lp, M)`
fn relative_frame(w: &mut W<'_>, lp: Id, mat: &M4) -> R<M4> {
    crate::draw::cutters_read::relative_frame(w, lp, mat)
}
enum Body {
    Mesh(crate::mep_write::BodyItems),
    Frame(Id),
}
/// `writeFeature(w, c, host, body, add)`: an opening (IfcRelVoidsElement) or, for an added solid, a projection (IfcRelProjectsElement) on the
/// element, marked as this cutter's.
fn write_feature(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, body: Body, add: bool, filled: &mut bool) -> R<Id> {
    let fr = match &body {
        Body::Frame(f) => *f,
        Body::Mesh(_) => w.axis_frame([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])?,
    };
    let lp = w.make("IFCLOCALPLACEMENT", vec![JV::H(host.lp), JV::H(fr)])?;
    let cls = if add { "IFCPROJECTIONELEMENT" } else { "IFCOPENINGELEMENT" };
    let g = w.guid();
    let oh = w.owner_history();
    let nm = if c.name.is_empty() { w.l(&word("model.cutter")) } else { w.l(&c.name) };
    let ty = w.l(CUTTER_TYPE);
    let mut args = vec![g, oh, nm, JV::Null, ty, JV::H(lp), JV::Null, JV::Null];
    if w.v4 {
        args.push(JV::s(if add { "NOTDEFINED" } else { "RECESS" }));
    }
    let oid = w.make(cls, args)?;
    match body {
        Body::Mesh(b) => {
            let rep = w.rep("body", "Body", b.ty, &b.items)?;
            w.set_shape(oid, &[rep])?;
        }
        Body::Frame(_) => {
            let prof = profile_of(w, c)?;
            let ex = w.extrude(prof, 0.0, c.height)?;
            let rep = w.rep("body", "Body", "SweptSolid", &[ex])?;
            w.set_shape(oid, &[rep])?;
        }
    }
    let g2 = w.guid();
    let oh2 = w.owner_history();
    w.make(
        if add { "IFCRELPROJECTSELEMENT" } else { "IFCRELVOIDSELEMENT" },
        vec![g2, oh2, JV::Null, JV::Null, JV::H(host.id), JV::H(oid)],
    )?;
    w.upsert_pset(
        oid,
        CUTTER_OPEN_PSET,
        &[
            row("Cutter", "IFCIDENTIFIER", P::s(&c.guid)),
            row("Element", "IFCIDENTIFIER", P::s(&host.guid)),
            row("Volume", "IFCVOLUMEMEASURE", P::Num(0.0)),
        ],
    )?;
    // MW.1647: a family's cut is filled by the family element (one opening per element: IFC allows it one)
    if !c.derived.is_empty()
        && !add
        && !*filled
        && let Some(sid) = s.id
    {
        let g3 = w.guid();
        let oh3 = w.owner_history();
        w.make("IFCRELFILLSELEMENT", vec![g3, oh3, JV::Null, JV::Null, JV::H(oid), JV::H(sid)])?;
        *filled = true;
    }
    Ok(oid)
}
fn make_opening(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, mat: &M4, filled: &mut bool) -> R<Id> {
    let r = relative_frame(w, host.lp, mat)?; // the solid in the element's own axes (mm)
    if c.shape == "solid" {
        let b = solid_body(w, s, &r)?;
        return write_feature(w, c, s, host, Body::Mesh(b), false, filled);
    }
    let fr = w.axis_frame([r[12], r[13], r[14]], [r[8], r[9], r[10]], [r[0], r[1], r[2]])?;
    write_feature(w, c, s, host, Body::Frame(fr), false, filled)
}
/// `solidMeshes(c, R)`: the solid in the axes R leads into, as closed meshes (a cylinder has 96 sides here)
fn solid_meshes(c: &Cutter, s: &SolidInfo, r: &M4) -> Vec<Mesh> {
    if c.shape == "solid" {
        let tris: Vec<Tri> = s.mesh.iter().map(|t| t.map(|p| apply4(r, p[0], p[1], p[2]))).collect();
        return vec![mesh_of_tris(&tris)];
    }
    let mut q = c.clone();
    if c.shape == "cylinder" {
        q.shape = "outline".into();
        q.points = (0..96)
            .map(|i| {
                let a = (f64::from(i) / 96.0) * 2.0 * std::f64::consts::PI;
                [m::cos(a) * c.diameter / 2.0, m::sin(a) * c.diameter / 2.0]
            })
            .collect();
    }
    prisms_of(&Source { shape: shape_of(&q), ..Source::default() }, r)
        .iter()
        .map(|pr: &Prism| {
            let n = pr.bottom.len();
            let mut tris: Vec<Tri> = Vec::new();
            for i in 1..n.saturating_sub(1) {
                tris.push([pr.bottom[0], pr.bottom[i + 1], pr.bottom[i]]);
                tris.push([pr.top[0], pr.top[i], pr.top[i + 1]]);
            }
            for i in 0..n {
                let j = (i + 1) % n;
                tris.push([pr.bottom[i], pr.bottom[j], pr.top[j]]);
                tris.push([pr.bottom[i], pr.top[j], pr.top[i]]);
            }
            mesh_of_tris(&tris)
        })
        .collect()
}
/// `ownMesh(w, host)`: the element's body as it stands (openings and what was added included) in its own axes (mm)
fn own_mesh(w: &mut W<'_>, host: &Cand) -> R<Mesh> {
    let i = relative_frame(w, host.lp, &IDENT)?;
    let tris: Vec<Tri> = world_tris(w, host.id)?.iter().map(|t| t.map(|p| apply4(&i, p[0], p[1], p[2]))).collect();
    Ok(mesh_of_tris(&tris))
}
/// `meets(w, c, host, M, { touch })`: does the solid's mesh meet the element's body? touch: a face against a face counts (grown by 1 mm).
pub fn meets(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, mat: &M4, touch: bool) -> R<bool> {
    if !has_manifold() {
        return Ok(true);
    }
    let body = own_mesh(w, host)?;
    if body.is_empty() {
        return Ok(false);
    }
    let rf = relative_frame(w, host.lp, mat)?;
    for mut piece in solid_meshes(c, s, &rf) {
        if touch && let Some((lo, hi)) = bnd(&piece) {
            for i in 0..piece.pos.len() {
                let k = i % 3;
                let (mid, size) = ((lo[k] + hi[k]) / 2.0, hi[k] - lo[k]);
                piece.pos[i] = mid + (piece.pos[i] - mid) * (if size > 0.0 { (size + 2.0) / size } else { 1.0 });
            }
        }
        let Some(r) = bool_("INTERSECTION", &body, &piece) else { return Ok(true) };
        if !r.is_empty() && r.volume().abs() > 1.0 {
            return Ok(true); // mm³
        }
    }
    Ok(false)
}
/// `meshBody(w, mesh)`: a closed mesh (mm) as items of a body: a face set, or a faceted BREP in IFC 2x3
pub fn mesh_body(w: &mut W<'_>, mesh: &Mesh) -> R<crate::mep_write::BodyItems> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut positions: Vec<f64> = Vec::new();
    let mut indices: Vec<usize> = Vec::new();
    let q = &mesh.pos;
    let ix: Vec<usize> = mesh
        .idx
        .iter()
        .map(|&i| {
            let i = i as usize;
            let p = [q[3 * i], q[3 * i + 1], q[3 * i + 2]];
            let k = p.iter().map(|v| crate::js::num_str(m::round(v * 100.0))).collect::<Vec<_>>().join(",");
            *at.entry(k).or_insert_with(|| {
                let n = positions.len() / 3;
                positions.extend_from_slice(&p);
                n
            })
        })
        .collect();
    let mut t = 0;
    while t + 2 < ix.len() {
        if ix[t] != ix[t + 1] && ix[t + 1] != ix[t + 2] && ix[t] != ix[t + 2] {
            indices.extend_from_slice(&ix[t..t + 3]);
        }
        t += 3;
    }
    mesh_body_items(w, &positions, &indices)
}
/// `makeKeep(w, c, host, M)`: a box round the element less the solid, written as a closed faceted body → the opening, or None when the box has
/// nothing outside the solid.
fn make_keep(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, mat: &M4, filled: &mut bool) -> R<Option<Id>> {
    let rf = relative_frame(w, host.lp, mat)?;
    let body = own_mesh(w, host)?;
    let Some((blo, bhi)) = bnd(&body) else { return Err(JsErr("no body or no boolean engine".into())) };
    if !has_manifold() {
        return Err(JsErr("no body or no boolean engine".into()));
    }
    let p = 100.0;
    let lo: Vec<f64> = blo.iter().map(|v| v - p).collect();
    let hi: Vec<f64> = bhi.iter().map(|v| v + p).collect();
    let mut out = mesh_of_tris(&box_tris([lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]));
    for piece in solid_meshes(c, s, &rf) {
        let Some(next) = bool_("DIFFERENCE", &out, &piece) else { return Err(JsErr("the solid could not be taken from the box".into())) };
        out = next;
    }
    if out.is_empty() {
        return Ok(None);
    }
    // the mesh as a body: positions are the engine's (mm), merged at 1e-6 of a file unit
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut positions: Vec<f64> = Vec::new();
    let mut indices: Vec<usize> = Vec::new();
    let q = &out.pos;
    let ix: Vec<usize> = out
        .idx
        .iter()
        .map(|&i| {
            let i = i as usize;
            let qq = [w.u(q[3 * i]), w.u(q[3 * i + 1]), w.u(q[3 * i + 2])];
            let k = qq.iter().map(|v| crate::js::num_str(m::round(v * 1e6))).collect::<Vec<_>>().join(",");
            *at.entry(k).or_insert_with(|| {
                let n = positions.len() / 3;
                positions.extend_from_slice(&[q[3 * i], q[3 * i + 1], q[3 * i + 2]]);
                n
            })
        })
        .collect();
    let mut t = 0;
    while t + 2 < ix.len() {
        if ix[t] != ix[t + 1] && ix[t + 1] != ix[t + 2] && ix[t] != ix[t + 2] {
            indices.extend_from_slice(&ix[t..t + 3]);
        }
        t += 3;
    }
    let b = mesh_body_items(w, &positions, &indices)?;
    Ok(Some(write_feature(w, c, s, host, Body::Mesh(b), false, filled)?))
}

/// One material layer of an element (`layersOfHost`).
#[derive(Clone, Debug, PartialEq)]
pub struct HostLayer {
    pub index: usize,
    pub material_id: Option<Id>,
    pub name: String,
    pub t: f64,
}
/// `layersOfHost(w, id)`: the element's material layers (from the element, else its type) and the one an added solid takes unless told otherwise:
/// the thickest structural (or core) layer, else the thickest. → (layers, default)
pub fn layers_of_host(w: &mut W<'_>, id: Id) -> R<(Vec<HostLayer>, Option<usize>)> {
    let mut def: Option<Id> = w.material_rel(id)?.and_then(|r| r.1);
    if def.is_none() {
        for rid in w.ids("IFCRELDEFINESBYTYPE") {
            let r = w.must(rid)?;
            if r.a("RelatedObjects").hrefs().iter().any(|h| id_key(*h) == id_key(id)) {
                def = match r.a("RelatingType").href() {
                    Some(t) => w.material_rel(t)?.and_then(|x| x.1),
                    None => None,
                };
                break;
            }
        }
    }
    let mut line = match def {
        Some(d) => w.line(d)?,
        None => None,
    };
    if let Some(l) = &line
        && let Some(fl) = l.a("ForLayerSet").href()
    {
        line = w.line(fl)?;
    }
    let walls = read_model_walls(w, None)?;
    let known: Option<Vec<(bool, String)>> =
        walls.iter().find(|x| id_key(x.base.id) == id_key(id)).and_then(|x| x.assembly_layers.as_ref()).map(|ls| {
            ls.iter()
                .map(|l| {
                    (
                        l.get("core").is_some_and(|c| c.as_bool().unwrap_or(false)),
                        l.get("function").and_then(|f| f.as_str()).unwrap_or("").to_string(),
                    )
                })
                .collect()
        });
    let mut layers: Vec<HostLayer> = Vec::new();
    if let Some(l) = &line {
        for (index, h) in l.a("MaterialLayers").hrefs().iter().enumerate() {
            let ll = w.line(*h)?;
            let mat = ll.as_ref().and_then(|x| x.a("Material").href());
            let name = match mat {
                Some(mid) => w.line(mid)?.map(|m| m.a("Name").text_or_empty()).unwrap_or_default(),
                None => String::new(),
            };
            let t = ll.as_ref().map_or(0.0, |x| {
                let v = x.a("LayerThickness").val();
                if v.truthy() { v.number() } else { 0.0 }
            });
            layers.push(HostLayer { index, material_id: mat, name, t: t * w.unit_mm });
        }
    }
    let structural = |l: &HostLayer| match &known {
        Some(k) if k.len() == layers.len() => k.get(l.index).is_some_and(|(core, f)| *core || f == "structure"),
        _ => false,
    };
    let solid: Vec<&HostLayer> = layers.iter().filter(|l| l.material_id.is_some() && l.t > 0.0).collect();
    let pool: Vec<&HostLayer> =
        if solid.iter().any(|l| structural(l)) { solid.iter().copied().filter(|l| structural(l)).collect() } else { solid };
    let mut dflt: Option<&HostLayer> = None;
    for l in pool {
        if dflt.is_none_or(|d| l.t > d.t) {
            dflt = Some(l);
        }
    }
    let d = dflt.map(|l| l.index);
    Ok((layers, d))
}
/// `clearOpenings(w, c, host, R)`: the added solid with the element's own openings (doors, windows, floor holes) carried on through it, so that they
/// still go through what is added in front of them: → meshes in the element's axes, or None when no opening is in its way. Openings are taken
/// straight on through, across a wall (its Y) or down a floor (Z); a niche or recess, which does not go through, is not.
fn clear_openings(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, r: &M4) -> R<Option<Vec<Mesh>>> {
    if !has_manifold() {
        return Ok(None);
    }
    let axis = if host.kind == "wall" { 1 } else { 2 };
    let hi = w.host_index()?;
    let list = hi.voids.get(&id_key(host.id)).cloned().unwrap_or_default();
    if list.is_empty() {
        return Ok(None);
    }
    let i = relative_frame(w, host.lp, &IDENT)?;
    let mut local = |w: &mut W<'_>, id: Id| -> R<Mesh> {
        let tris: Vec<Tri> = world_tris(w, id)?.iter().map(|t| t.map(|p| apply4(&i, p[0], p[1], p[2]))).collect();
        Ok(mesh_of_tris(&tris))
    };
    let Some((own_lo, own_hi)) = bnd(&local(w, host.id)?) else { return Ok(None) };
    let mut pieces = solid_meshes(c, s, r);
    let mut changed = false;
    for oid in list {
        let o = local(w, oid)?;
        let Some((blo, bhi)) = bnd(&o) else { continue };
        if blo[axis] > own_lo[axis] + 1.0 || bhi[axis] < own_hi[axis] - 1.0 {
            continue;
        }
        for k in 0..pieces.len() {
            let Some((slo, shi)) = bnd(&pieces[k]) else { continue };
            let lo = m::min(blo[axis], slo[axis] - 1.0);
            let hi2 = m::max(bhi[axis], shi[axis] + 1.0);
            let mut tunnel = local(w, oid)?;
            let mut j = axis;
            while j < tunnel.pos.len() {
                tunnel.pos[j] = lo + (tunnel.pos[j] - blo[axis]) * (hi2 - lo) / (bhi[axis] - blo[axis]);
                j += 3;
            }
            let meet = bool_("INTERSECTION", &pieces[k], &tunnel);
            match meet {
                Some(mm) if !mm.is_empty() => {}
                _ => continue,
            }
            if let Some(rest) = bool_("DIFFERENCE", &pieces[k], &tunnel) {
                pieces[k] = rest;
                changed = true;
            }
        }
    }
    Ok(if changed { Some(pieces.into_iter().filter(|m| !m.is_empty()).collect()) } else { None })
}
fn material_name(w: &mut W<'_>, id: Id) -> R<String> {
    Ok(w.line(id)?.map(|l| l.a("Name").text_or_empty()).unwrap_or_default())
}
/// `makeProjection(w, c, host, M)`: Add: the projection, in the material of the chosen layer (named in its property set)
fn make_projection(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, mat: &M4, filled: &mut bool) -> R<Option<Id>> {
    let r = relative_frame(w, host.lp, mat)?;
    let clear = clear_openings(w, c, s, host, &r)?;
    if let Some(cl) = &clear
        && cl.is_empty()
    {
        return Ok(None); // all of it stands in an opening
    }
    let body = if let Some(cl) = clear {
        let mut all = Mesh::new();
        for m in &cl {
            all.append(m, None);
        }
        Body::Mesh(mesh_body(w, &all)?)
    } else if c.shape == "solid" {
        Body::Mesh(solid_body(w, s, &r)?)
    } else {
        Body::Frame(w.axis_frame([r[12], r[13], r[14]], [r[8], r[9], r[10]], [r[0], r[1], r[2]])?)
    };
    let oid = write_feature(w, c, s, host, body, true, filled)?;
    let (layers, dflt) = layers_of_host(w, host.id)?;
    let pick = match c.layer {
        Some(l) if l.fract() == 0.0 && layers.get(l as usize).is_some_and(|x| x.material_id.is_some()) && l >= 0.0 => Some(l as usize),
        _ => dflt,
    };
    let layer = pick.and_then(|i| layers.get(i));
    let own: Option<Id> = match layer {
        Some(l) => l.material_id,
        None => match w.material_rel(host.id)?.and_then(|r| r.1) {
            Some(d) if w.line(d)?.is_some_and(|l| l.class.eq_ignore_ascii_case("IFCMATERIAL")) => Some(d),
            _ => None,
        },
    };
    if let Some(o) = own {
        w.associate_material(oid, o)?;
    }
    let mname = match own {
        Some(o) => material_name(w, o)?,
        None => String::new(),
    };
    w.upsert_pset(
        oid,
        CUTTER_OPEN_PSET,
        &[row("Layer", "IFCLABEL", P::s(&layer.map_or(String::new(), |l| l.index.to_string()))), row("Material", "IFCLABEL", P::s(&mname))],
    )?;
    Ok(Some(oid))
}

// ---------------------------------------------------------------------------------------------------------------- a mass: keep inside, add
fn body_reps(w: &mut W<'_>, id: Id) -> R<Vec<Id>> {
    let p = w.line(id)?;
    let sh = match p.as_ref().and_then(|p| p.a("Representation").href()) {
        Some(r) => w.line(r)?,
        None => None,
    };
    let reps: Vec<Id> = sh.map(|s| s.a("Representations").hrefs()).unwrap_or_default();
    let mut body = Vec::new();
    for r in &reps {
        let ident = w.line(*r)?.map(|l| l.a("RepresentationIdentifier").text_or_empty()).unwrap_or_default();
        if ident.to_lowercase() == "body" {
            body.push(*r);
        }
    }
    Ok(if body.is_empty() { reps } else { body })
}
/// `unwrapMass(w, id)`: the mass's own solids back, every boolean round them gone
fn unwrap_mass(w: &mut W<'_>, id: Id) -> R<()> {
    let Some(ps) = w.read_pset(id, CUTTER_MASS_PSET)? else { return Ok(()) };
    let rep_type = match ps.get("RepType") {
        Some(p) if p.truthy() => p.string(),
        _ => return Ok(()),
    };
    let bools: HashSet<u64> = w.ids("IFCBOOLEANRESULT").into_iter().map(id_key).collect();
    for rid in body_reps(w, id)? {
        let mut rep = w.touch(rid)?;
        let mut dead: Vec<(Id, Id)> = Vec::new();
        let mut changed = false;
        let items: Vec<JV> = rep
            .a("Items")
            .hrefs()
            .into_iter()
            .map(|h| {
                let mut it = h;
                while bools.contains(&id_key(it)) {
                    let Ok(Some(b)) = w.line(it) else { break };
                    let (Some(second), Some(first)) = (b.a("SecondOperand").href(), b.a("FirstOperand").href()) else { break };
                    dead.push((it, second));
                    it = first;
                    changed = true;
                }
                JV::H(it)
            })
            .collect();
        rep.set("Items", JV::L(items));
        if !changed {
            continue;
        }
        let lab = w.l(&rep_type);
        rep.set("RepresentationType", lab);
        w.write(&mut rep)?;
        for (b, second) in dead {
            w.drop_tree(second)?;
            w.touch_only(b)?;
            w.api.delete(b);
        }
    }
    let rows = [row("RepType", "IFCLABEL", P::s(""))];
    w.upsert_pset(id, CUTTER_MASS_PSET, &rows)?;
    Ok(())
}
type Undo = Vec<(Id, Vec<Id>, Vec<(Id, Id)>)>;
/// `wrapMass(w, c, host, M)`: the mass's solids joined with (add) or kept inside (keep) the cutter's solid. → what takes this one back.
fn wrap_mass(w: &mut W<'_>, c: &Cutter, s: &SolidInfo, host: &Cand, mat: &M4) -> R<Undo> {
    let r = relative_frame(w, host.lp, mat)?;
    let op = if c.mode == "keep" { "INTERSECTION" } else { "UNION" };
    let has = w.read_pset(host.id, CUTTER_MASS_PSET)?.is_some_and(|p| p.get("RepType").is_some_and(P::truthy));
    if !has {
        let reps = body_reps(w, host.id)?;
        let first = match reps.first() {
            Some(r0) => w.line(*r0)?,
            None => None,
        };
        let ty = first.map(|l| l.a("RepresentationType").text_or_empty()).unwrap_or_default();
        w.upsert_pset(host.id, CUTTER_MASS_PSET, &[row("RepType", "IFCLABEL", P::s(if ty.is_empty() { "SweptSolid" } else { &ty }))])?;
    }
    let mut undo: Undo = Vec::new();
    for rid in body_reps(w, host.id)? {
        let mut rep = w.touch(rid)?;
        let was: Vec<Id> = rep.a("Items").hrefs();
        let mut made: Vec<(Id, Id)> = Vec::new();
        let mut items: Vec<JV> = Vec::new();
        for (i, item) in was.iter().enumerate() {
            if c.mode == "add" && i > 0 {
                items.push(JV::H(*item)); // joined once
                continue;
            }
            let solid0: Id = if c.shape == "solid" {
                let b = solid_body(w, s, &r)?;
                *b.items.first().ok_or_else(|| JsErr("TypeError: items".into()))?
            } else {
                let fr = w.axis_frame([r[12], r[13], r[14]], [r[8], r[9], r[10]], [r[0], r[1], r[2]])?;
                let prof = profile_of(w, c)?;
                w.extrude_at(prof, fr, c.height, [0.0, 0.0, 1.0])?
            };
            let b = w.make("IFCBOOLEANRESULT", vec![JV::e(op), JV::H(*item), JV::H(solid0)])?;
            made.push((b, solid0));
            items.push(JV::H(b));
        }
        rep.set("Items", JV::L(items));
        let lab = w.l("CSG");
        rep.set("RepresentationType", lab);
        w.write(&mut rep)?;
        undo.push((rid, was, made));
    }
    Ok(undo)
}
fn unwrap_undo(w: &mut W<'_>, undo: Undo) -> R<()> {
    for (rid, was, made) in undo {
        let mut rep = w.touch(rid)?;
        rep.set("Items", JV::L(was.iter().map(|x| JV::H(*x)).collect()));
        w.write(&mut rep)?;
        for (b, solid) in made {
            w.drop_tree(solid)?;
            w.touch_only(b)?;
            w.api.delete(b);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------- quantities
/// `quantity(w, id, set, name)`: a base quantity's number, or None
pub fn quantity(w: &mut W<'_>, id: Id, set: &str, name: &str) -> R<Option<f64>> {
    let Some((_, _, l)) = w.def_named(id, set)? else { return Ok(None) };
    for h in l.a("Quantities").hrefs() {
        let Some(q) = w.line(h)? else { continue };
        if q.a("Name").val_str().as_deref() == Some(name) {
            let v = q.a(if name == "NetVolume" { "VolumeValue" } else { "AreaValue" }).val();
            return Ok(Some(v.number()));
        }
    }
    Ok(None)
}
/// `facesOf(w, id)`: the element's two big faces, from its mesh before this cut: the unit normal (world) and where they lie along it (mm), or None.
pub struct Faces {
    pub n: V3,
    pub lo: f64,
    pub hi: f64,
}
pub fn faces_of(w: &mut W<'_>, id: Id) -> R<Option<Faces>> {
    let mm = w.unit_mm;
    let mut sum: Vec<(String, V3, f64)> = Vec::new(); // area per direction, a direction and its opposite counted together
    let mut all: Vec<V3> = Vec::new();
    for (mesh, m) in meshes_of(w, id)? {
        let p = &mesh.pos;
        let at = |i: usize| -> V3 {
            [
                (m[0] * p[3 * i] + m[4] * p[3 * i + 1] + m[8] * p[3 * i + 2] + m[12]) * mm,
                (m[1] * p[3 * i] + m[5] * p[3 * i + 1] + m[9] * p[3 * i + 2] + m[13]) * mm,
                (m[2] * p[3 * i] + m[6] * p[3 * i + 1] + m[10] * p[3 * i + 2] + m[14]) * mm,
            ]
        };
        let mut t = 0;
        while t + 2 < mesh.idx.len() {
            let (a, b, c) = (at(mesh.idx[t] as usize), at(mesh.idx[t + 1] as usize), at(mesh.idx[t + 2] as usize));
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let len = m::hypot3(n[0], n[1], n[2]);
            all.push(a);
            all.push(b);
            all.push(c);
            t += 3;
            if !(len > 1e-6) {
                continue;
            }
            let lead = match n.iter().find(|x| x.abs() > len * 1e-3) {
                Some(x) if *x < 0.0 => -1.0,
                _ => 1.0,
            };
            n = [(n[0] / len) * lead, (n[1] / len) * lead, (n[2] / len) * lead];
            let key = n.iter().map(|x| crate::js::to_fixed(*x, 3)).collect::<Vec<_>>().join(",");
            match sum.iter_mut().find(|e| e.0 == key) {
                Some(e) => e.2 += len / 2.0,
                None => sum.push((key, n, len / 2.0)),
            }
        }
    }
    let mut best: Option<&(String, V3, f64)> = None;
    for e in &sum {
        if best.is_none_or(|b| e.2 > b.2) {
            best = Some(e);
        }
    }
    let Some(best) = best else { return Ok(None) };
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &all {
        let d = p[0] * best.1[0] + p[1] * best.1[1] + p[2] * best.1[2];
        if d < lo {
            lo = d;
        }
        if d > hi {
            hi = d;
        }
    }
    Ok(Some(Faces { n: best.1, lo, hi }))
}
/// `goesThrough(c, M, f)`: does the solid come out of both faces?
pub fn goes_through(c: &Cutter, s: &SolidInfo, mat: &M4, f: Option<&Faces>) -> bool {
    let Some(f) = f else { return false };
    if !(f.hi - f.lo > 2.0) {
        return false;
    }
    let n = f.n;
    let ex = if n[2].abs() < 0.9 { [-n[1], n[0], 0.0] } else { [1.0, 0.0, 0.0] };
    let ey = [n[1] * ex[2] - n[2] * ex[1], n[2] * ex[0] - n[0] * ex[2], n[0] * ex[1] - n[1] * ex[0]];
    prisms_of(&source_in(c, s), mat)
        .iter()
        .any(|pr| [f.lo + 0.5, f.hi - 0.5].iter().all(|d| !slices_of(pr, [n[0] * d, n[1] * d, n[2] * d], n, ex, ey).is_empty()))
}
fn area_of_qto(set: &str) -> Option<&'static str> {
    match set {
        "Qto_WallBaseQuantities" => Some("NetSideArea"),
        "Qto_SlabBaseQuantities" | "Qto_RoofBaseQuantities" | "Qto_CoveringBaseQuantities" => Some("NetArea"),
        _ => None,
    }
}
fn pnum(ps: &Option<HashMap<String, P>>, k: &str) -> Option<f64> {
    ps.as_ref().and_then(|p| p.get(k)).filter(|v| !matches!(v, P::Undef)).map(P::number)
}
/// `deduct(w, id, cut, through, add)`: take `cut` m³ off (and put `add` m³ on) the element's NetVolume, and what goes right through (`through` m³)
/// off its net area as volume ÷ thickness, each from the number it had before any cutter (0 = give it back). → the area taken off, m².
pub fn deduct(w: &mut W<'_>, id: Id, cut: f64, through: f64, add: f64) -> R<f64> {
    let mut set: Option<&str> = None;
    for s in QTOS {
        if quantity(w, id, s, "NetVolume")?.is_some() {
            set = Some(s);
            break;
        }
    }
    let rec = w.read_pset(id, DEDUCT_PSET)?;
    let had = rec.is_some() && (pnum(&rec, "Cut").is_some_and(|v| v > 0.0) || pnum(&rec, "Added").is_some_and(|v| v > 0.0));
    let Some(set) = set else { return Ok(0.0) };
    if !(cut > 0.0) && !(add > 0.0) && !had {
        return Ok(0.0);
    }
    // rewritten since: that is the new base
    let before = |now: f64, written: Option<f64>, base: Option<f64>| -> f64 {
        match (had, written) {
            (true, Some(wr)) if (now - wr).abs() < 1e-5 => base.unwrap_or(f64::NAN),
            _ => now,
        }
    };
    let now_v = quantity(w, id, set, "NetVolume")?.unwrap_or(f64::NAN);
    let base = before(now_v, pnum(&rec, "Written"), pnum(&rec, "Base"));
    let net = round_d(m::max(0.0, base - cut + add), 6);
    w.upsert_qto(id, set, &[("NetVolume".to_string(), "volume", net * 1e9)])?;
    let mut props: Vec<Row> = vec![
        row("Base", "IFCVOLUMEMEASURE", P::Num(round_d(base, 6))),
        row("Written", "IFCVOLUMEMEASURE", P::Num(net)),
        row("Cut", "IFCVOLUMEMEASURE", P::Num(round_d(cut, 6))),
        row("Added", "IFCVOLUMEMEASURE", P::Num(round_d(add, 6))),
    ];
    let name = area_of_qto(set);
    let now_a = match name {
        Some(n) => quantity(w, id, set, n)?,
        None => None,
    };
    let mut area = 0.0;
    if let (Some(name), Some(now_a)) = (name, now_a) {
        let base_a = before(now_a, pnum(&rec, "AreaWritten"), pnum(&rec, "AreaBase"));
        area = if base > 0.0 { m::min(base_a, through * (base_a / base)) } else { 0.0 }; // base volume ÷ base area = the thickness
        let net_a = round_d(base_a - area, 6);
        w.upsert_qto(id, set, &[(name.to_string(), "area", net_a * 1e6)])?;
        props.push(row("AreaBase", "IFCAREAMEASURE", P::Num(round_d(base_a, 6))));
        props.push(row("AreaWritten", "IFCAREAMEASURE", P::Num(net_a)));
        props.push(row("Area", "IFCAREAMEASURE", P::Num(round_d(area, 6))));
    }
    w.upsert_pset(id, DEDUCT_PSET, &props)?;
    Ok(area)
}
/// What the cutters took out of one element: `cut` (taken out or trimmed away), `add`, `net` (m³), `area` (m² taken off).
#[derive(Clone, Debug, PartialEq)]
pub struct CutVolume {
    pub cut: f64,
    pub add: f64,
    pub net: f64,
    pub area: f64,
}
/// `cutVolumes(w, ids)`: of the elements the cutters changed
pub fn cut_volumes(w: &mut W<'_>, list: &[Id]) -> R<Vec<(Id, CutVolume)>> {
    let mut out = Vec::new();
    for &id in list {
        let rec = w.read_pset(id, DEDUCT_PSET)?;
        if rec.is_some() && (pnum(&rec, "Cut").is_some_and(|v| v > 0.0) || pnum(&rec, "Added").is_some_and(|v| v > 0.0)) {
            let n0 = |k: &str| match pnum(&rec, k) {
                Some(v) if v != 0.0 && !v.is_nan() => v,
                _ => 0.0,
            };
            out.push((
                id,
                CutVolume {
                    cut: pnum(&rec, "Cut").unwrap_or(f64::NAN),
                    add: n0("Added"),
                    net: pnum(&rec, "Written").unwrap_or(f64::NAN),
                    area: n0("Area"),
                },
            ));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------------- the sync
/// `followSleeves(w)` (sleeves-model.js): a model that holds sleeves is refused here, because putting them on their runs again stands on the MEP run
/// layout, which this port does not run for cutters; a model without sleeves goes through.
fn follow_sleeves(w: &mut W<'_>) -> R<()> {
    for id in w.ids("IFCGROUP") {
        if w.read_pset(id, "CadCraft_Sleeve")?.is_some() {
            return Err(JsErr("followSleeves is not ported (sleeves-model.js)".into()));
        }
    }
    Ok(())
}
/// What `syncCutters(w)` made.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SyncResult {
    pub made: usize,
    pub dropped: usize,
    pub failed: usize,
}
/// An opening or projection of ours that no cutter claims (a copied wall brings its own along): gone.
fn orphans(w: &mut W<'_>, list: &[Cutter]) -> R<Vec<Id>> {
    let mine: HashSet<u64> = list.iter().flat_map(|c| c.openings.iter().map(|o| id_key(o.id))).collect();
    let mut out = Vec::new();
    for cls in ["IFCOPENINGELEMENT", "IFCPROJECTIONELEMENT"] {
        for id in w.ids(cls) {
            if mine.contains(&id_key(id)) {
                continue;
            }
            if w.line(id)?.is_some_and(|l| l.a("ObjectType").val_str().as_deref() == Some(CUTTER_TYPE)) {
                out.push(id);
            }
        }
    }
    Ok(out)
}
fn bump(map: &mut Vec<(Id, f64)>, id: Id, v: f64) {
    match map.iter_mut().find(|e| id_key(e.0) == id_key(id)) {
        Some(e) => e.1 += v,
        None => map.push((id, v)),
    }
}
fn get(map: &[(Id, f64)], id: Id) -> f64 {
    map.iter().find(|e| id_key(e.0) == id_key(id)).map_or(0.0, |e| e.1)
}
fn is_deleted(w: &W<'_>, id: Id) -> R<bool> {
    Ok(w.line(id)?.is_none())
}
/// `syncCutters(w)`: every opening, projection and boolean these cutters should have, and no other; the elements one cannot cut are named on the cutter.
pub fn sync_cutters(w: &mut W<'_>) -> R<SyncResult> {
    let mut res = SyncResult::default();
    let mut list = read_cutters(w)?;
    let lost = orphans(w, &list)?;
    if !lost.is_empty() {
        w.drop_product(&lost)?;
        res.dropped += lost.len();
    }
    let masses = masses_of(w)?;
    for (mid, _) in &masses {
        unwrap_mass(w, *mid)?;
    }
    let mut before: Vec<Id> = Vec::new();
    for c in &list {
        for o in &c.openings {
            if let Some(h) = o.host
                && !before.iter().any(|x| id_key(*x) == id_key(h))
            {
                before.push(h);
            }
        }
    }
    let old: Vec<Id> = list.iter().flat_map(|c| c.openings.iter().map(|o| o.id)).collect();
    if !old.is_empty() {
        w.drop_product(&old)?;
        res.dropped += old.len();
    }
    if !list.is_empty() {
        follow_sleeves(w)?; // MW.1279: the hosts are whole now
        list = read_cutters(w)?;
        for c in list.iter_mut() {
            c.openings = Vec::new();
        }
    }
    let cands = if list.is_empty() { Vec::new() } else { candidates_of(w)? };
    let mut boxes: HashMap<u64, Option<(V3, V3)>> = HashMap::new();
    let mut removed: Vec<(Id, f64)> = Vec::new();
    let mut added: Vec<(Id, f64)> = Vec::new();
    let mut mass_touched: HashSet<u64> = HashSet::new();
    let mut through: Vec<(Id, f64)> = Vec::new();
    let mut faces: HashMap<u64, Option<Faces>> = HashMap::new();
    let levels: HashSet<String> =
        if list.is_empty() { HashSet::new() } else { read_levels(w)?.into_iter().filter_map(|l| l.guid).collect() };
    struct Out {
        failed: Vec<String>,
        made: Vec<Id>,
        change: Vec<String>,
        filled: bool,
    }
    let mut out: Vec<Out> = list.iter().map(|_| Out { failed: Vec::new(), made: Vec::new(), change: Vec::new(), filled: false }).collect();
    let mut solids: Vec<SolidInfo> = Vec::new();
    for c in &list {
        solids.push(lazy_solid(w, c)?);
    }
    // MW.1522: on walls and floors what is added comes first, then what is kept inside, then what is taken out; masses go in the order they always
    // did (all their booleans first)
    let phase_of = |c: &Cutter, h: &Cand| -> usize {
        if c.mode == "cut" {
            3
        } else if h.kind == "mass" {
            0
        } else if c.mode == "add" {
            1
        } else {
            2
        }
    };
    struct Todo {
        c: usize,
        h: Cand,
        m: M4,
    }
    let mut todo: Vec<Todo> = Vec::new();
    for (ci, c) in list.iter().enumerate() {
        let hosts = if levels.contains(&c.storey) { touched_by(w, c, &solids[ci], &cands, &mut boxes)? } else { Vec::new() };
        let mat = if hosts.is_empty() { None } else { Some(cutter_frame(w, &c.storey, c.origin, c.angles)?) };
        for h in hosts {
            if let Some(m) = mat {
                todo.push(Todo { c: ci, h, m });
            }
        }
    }
    // the big faces and thickness of each element as it was, before anything is put on it
    for t in &todo {
        if t.h.kind != "mass" && !t.h.curved && !faces.contains_key(&id_key(t.h.id)) {
            let f = faces_of(w, t.h.id)?;
            faces.insert(id_key(t.h.id), f);
        }
    }
    for phase in 0..4usize {
        for t in &todo {
            let c = &list[t.c];
            let h = &t.h;
            if phase_of(c, h) != phase {
                continue;
            }
            let s = &solids[t.c];
            if h.curved {
                out[t.c].failed.push(h.guid.clone()); // a curved wall takes none (as with niches)
                continue;
            }
            if c.mode != "cut" && !JOINABLE.contains(&h.kind.as_str()) {
                out[t.c].failed.push(h.guid.clone()); // roofs and ceilings take Cut only
                continue;
            }
            if c.mode == "keep" && h.kind != "mass" && c.targets.is_none() {
                continue; // Keep inside trims only what is ticked
            }
            let r: R<()> = (|| -> R<()> {
                let v0 = volume_of(w, h.id)?;
                let n0 = note_count();
                let mut filled = out[t.c].filled;
                let fin = |out: &mut Vec<Out>, filled: bool| out[t.c].filled = filled;
                if c.mode != "cut" && h.kind == "mass" {
                    let back = wrap_mass(w, c, s, h, &t.m)?;
                    let v1 = volume_of(w, h.id)?;
                    if v0.is_some() && (v1.is_none_or(|v| !(v > TINY)) || note_count() > n0) {
                        unwrap_undo(w, back)?;
                        out[t.c].failed.push(h.guid.clone()); // nothing would be left, or it could not be made
                    } else {
                        mass_touched.insert(id_key(h.id));
                        out[t.c].change.push(format!(
                            "{}:{}",
                            h.guid,
                            crate::js::num_str(round_d(v1.unwrap_or(0.0) - v0.unwrap_or(0.0), 6))
                        ));
                        boxes.remove(&id_key(h.id));
                    }
                    return Ok(());
                }
                if c.mode != "cut" && !meets(w, c, s, h, &t.m, c.mode == "add")? {
                    if c.mode == "keep" {
                        out[t.c].failed.push(h.guid.clone()); // outside: nothing would be left
                    }
                    return Ok(());
                }
                let oid = if c.mode == "add" {
                    make_projection(w, c, s, h, &t.m, &mut filled)?
                } else if c.mode == "keep" {
                    make_keep(w, c, s, h, &t.m, &mut filled)?
                } else {
                    Some(make_opening(w, c, s, h, &t.m, &mut filled)?)
                };
                fin(&mut out, filled);
                let Some(oid) = oid else { return Ok(()) }; // Keep inside with the element wholly inside the solid
                let v1 = volume_of(w, h.id)?;
                let took = match (v0, v1) {
                    (Some(a), Some(b)) => Some(if c.mode == "add" { b - a } else { a - b }),
                    _ => None,
                };
                let nothing = c.mode == "keep" && v1.is_some_and(|v| !(v > TINY));
                if nothing || took.is_some_and(|x| !(x > TINY)) {
                    // it changes nothing: not touched after all, unless the engine said it could not
                    w.drop_product(&[oid])?;
                    if nothing || took.is_some_and(|x| x < -TINY) || note_count() > n0 {
                        out[t.c].failed.push(h.guid.clone());
                    }
                    return Ok(());
                }
                if let Some(took) = took {
                    w.upsert_pset(oid, CUTTER_OPEN_PSET, &[row("Volume", "IFCVOLUMEMEASURE", P::Num(round_d(took, 6)))])?;
                    if c.mode == "add" {
                        bump(&mut added, h.id, took);
                    } else {
                        bump(&mut removed, h.id, took);
                        if h.kind == "mass" {
                            mass_touched.insert(id_key(h.id));
                        }
                        if h.kind != "mass" && goes_through(c, s, &t.m, faces.get(&id_key(h.id)).and_then(|f| f.as_ref())) {
                            bump(&mut through, h.id, took);
                        }
                    }
                }
                boxes.remove(&id_key(h.id));
                out[t.c].made.push(oid);
                res.made += 1;
                Ok(())
            })();
            if r.is_err() {
                out[t.c].failed.push(h.guid.clone());
            }
        }
    }
    for (ci, c) in list.iter().enumerate() {
        let (failed, made, change) = (out[ci].failed.clone(), out[ci].made.clone(), out[ci].change.clone());
        res.failed += failed.len();
        let rel = match c.rel {
            Some(r) if !is_deleted(w, r)? => Some(r),
            _ => None,
        };
        match (rel, made.is_empty()) {
            (Some(rel), false) => {
                let mut r = w.touch(rel)?;
                r.set("RelatedObjects", JV::L(made.iter().map(|x| JV::H(*x)).collect()));
                w.write(&mut r)?;
            }
            (Some(rel), true) => w.drop_product(&[rel])?,
            (None, false) => {
                let g = w.guid();
                let oh = w.owner_history();
                w.make(
                    "IFCRELASSIGNSTOGROUP",
                    vec![g, oh, JV::Null, JV::Null, JV::L(made.iter().map(|x| JV::H(*x)).collect()), JV::Null, JV::H(c.id)],
                )?;
            }
            (None, true) => {}
        }
        let mut uniq: Vec<String> = Vec::new();
        for f in &failed {
            if !uniq.contains(f) {
                uniq.push(f.clone());
            }
        }
        w.upsert_pset(
            c.id,
            CUTTER_PSET,
            &[row("Failed", "IFCTEXT", P::s(&uniq.join(","))), row("Mass", "IFCTEXT", P::s(&change.join(";")))],
        )?;
        let s = &solids[ci];
        if c.shape == "solid" && s.id.is_some() && !s.mesh.is_empty() {
            let b = box_of_tris(&s.mesh);
            let txt = b.iter().map(|v| crate::js::num_str(round_d(w.u(*v), 3))).collect::<Vec<_>>().join(",");
            w.upsert_pset(c.id, CUTTER_PSET, &[row("LastBox", "IFCTEXT", P::s(&txt))])?;
        }
    }
    let mut ids: Vec<Id> = before.clone();
    for (i, _) in removed.iter().chain(added.iter()) {
        if !ids.iter().any(|x| id_key(*x) == id_key(*i)) {
            ids.push(*i);
        }
    }
    for id in ids {
        if !is_deleted(w, id)? {
            deduct(w, id, get(&removed, id), get(&through, id), get(&added, id))?;
        }
    }
    // a mass states its volume as it now stands (it has no other quantities of its own)
    for (mid, _) in &masses {
        if mass_touched.contains(&id_key(*mid)) || quantity(w, *mid, MASS_QTO, "NetVolume")?.is_some() {
            if let Some(v) = volume_of(w, *mid)? {
                w.upsert_qto(*mid, MASS_QTO, &[("NetVolume".to_string(), "volume", v * 1e9)])?;
            }
        }
    }
    noteless(w)?;
    Ok(res)
}
/// `followSolidSources(W, api, mid)`: after a delete that is not a building-tool step, the cutters made from a solid are brought up to date. →
/// true when the file has such a cutter and the sync ran (inside the caller's journaled change).
pub fn follow_solid_sources(w: &mut W<'_>) -> R<bool> {
    if w.ids("IFCGROUP").is_empty() {
        return Ok(false);
    }
    if !read_cutters(w)?.iter().any(|c| c.shape == "solid") {
        return Ok(false);
    }
    sync_cutters(w)?;
    Ok(true)
}
/// The JSON of what `readCutters` + `candidatesOf` give, for tests
pub fn cand_json(c: &Cand) -> J {
    serde_json::json!({ "id": c.id, "guid": c.guid, "own": c.own, "kind": c.kind, "lp": c.lp, "curved": c.curved })
}
/// The JSON of one cutter's opening, for tests
pub fn opening_json(o: &CutterOpening) -> J {
    serde_json::json!({ "id": o.id, "volume": jnum(o.volume) })
}
#[allow(dead_code)]
fn unused(_: &QRow, _: f64) -> f64 {
    round6(0.0)
}

/// `addedPrism(w, o, I)`: a written projection's mesh in the axes `i` leads into (from the world), as a prism.
pub fn added_prism(w: &mut W<'_>, o: &CutterOpening, i: &M4) -> R<Option<Prism>> {
    let tris: Vec<Tri> = world_tris(w, o.id)?.iter().map(|t| t.map(|p| apply4(i, p[0], p[1], p[2]))).collect();
    if tris.is_empty() {
        return Ok(None);
    }
    let layer = match w.read_pset(o.id, CUTTER_OPEN_PSET)?.and_then(|p| p.get("Layer").cloned()) {
        None => None,
        Some(P::Str(s)) if s.is_empty() => None,
        Some(v) => Some(v.number()),
    };
    let bottom: Vec<V3> = tris.iter().flatten().copied().collect();
    Ok(Some(Prism { solid: true, mode: "add".into(), layer, tris, bottom, ..Prism::default() }))
}
/// `solidsByHost(w, storey)`: element → the prisms (in that storey's axes) of what changes it now, each saying its mode ('cut', 'keep' or 'add') and
/// its group (the cutter). In the order the JavaScript's Map fills (a host that is missing is the `None` key).
pub fn solids_by_host(w: &mut W<'_>, storey: Id) -> R<Vec<(Option<Id>, Vec<Prism>)>> {
    let mut out: Vec<(Option<Id>, Vec<Prism>)> = Vec::new();
    let list = read_cutters(w)?;
    if list.is_empty() {
        return Ok(out);
    }
    let inv = crate::draw::writer::inv4j(&w.storey_world(storey)?)?;
    fn put(out: &mut Vec<(Option<Id>, Vec<Prism>)>, host: Option<Id>, items: Vec<Prism>) {
        let k = host.map(id_key);
        match out.iter_mut().find(|(h, _)| h.map(id_key) == k) {
            Some(e) => e.1.extend(items),
            None => out.push((host, items)),
        }
    }
    for c in &list {
        if c.mode == "add" {
            for o in c.openings.iter().filter(|o| o.added) {
                if let Some(pr) = added_prism(w, o, &inv)? {
                    put(&mut out, o.host, vec![pr]);
                }
            }
        }
        if !c.openings.iter().any(|o| !o.added) {
            continue;
        }
        let frame = cutter_frame(w, &c.storey, c.origin, c.angles)?;
        let s = lazy_solid(w, c)?;
        let pr: Vec<Prism> = prisms_of(&source_in(c, &s), &mul4(&inv, &frame))
            .into_iter()
            .map(|p| Prism { mode: if c.mode == "keep" { "keep".into() } else { "cut".into() }, group: c.guid.clone(), ..p })
            .collect();
        for o in c.openings.iter().filter(|o| !o.added) {
            put(&mut out, o.host, pr.clone());
        }
    }
    Ok(out)
}
