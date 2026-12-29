//! model-floors.js (BimCraft 0.17.0), the half that writes: floors and slabs of any shape (0.6 DF.18): an outline drawn by hand, with openings cut
//! in it, framed with joists (DOME.30) or beam and block (MW.108), typed with layers (BK.24), shaped by points (MW.1655), raised or sunk (DOME.20),
//! on the ground (MW.1182). The reading half is `crate::model_floors` (`read_drawn_floors`); [`read_floors`] here adds the parts that need the other
//! ports (frame, shape, area, ground). Plan millimetres in the storey's own axes.
//!
//! Not here: the ground followers' registry (`addGroundFollower(rebuildFloorsOnGround)` / `addLevelFollower`): the host calls
//! [`rebuild_floors_on_ground`] after the ground or a level changed, and hands it `syncHeadroomCuts` of stair-ramp-cuts.js (not in this crate).

use cc_io_ifc::model::{Id, id_key};
use serde_json::Value as J;

use crate::api::{JsErr, R};
use crate::arch_rooms::area;
use crate::draw::element_types::{assign_type, release_type, type_total};
use crate::draw::levels::read_levels;
use crate::draw::qty_rules::{Rule, outline_area};
use crate::draw::resterrain::read_terrain;
use crate::draw::slabs::FLOOR_KINDS;
use crate::draw::tr;
use crate::draw::wall_openings::ground_lookup;
use crate::draw::wall_ops::{Ctx, op, settle};
use crate::draw::writer::{W, key_err, round6, row};
use crate::floor_falls_model::{body_item, sync_floor_falls};
use crate::floor_frame::{Frame, body_items as frame_items, clean_frame, read_frame, write_frame};
use crate::floor_shape::{Shape, ShapeFloor, cannot_shape, carry_shape, check_shape, read_shape, solid_of, write_shape};
use crate::model_floors::{
    AREA_PSET, DRAWN_PSET, DrawnFloor, FloorOpening, OPENING_PSET, inside, poly_problem, pts_text, read_drawn_floors, use_of,
};
use crate::quantity_method::rule_of;
use crate::wapi::{JV, P};

type Pt = [f64; 2];

pub const GROUND_MEASURES: [&str; 3] = ["high", "low", "mid"];
const SAMPLE_STEP: f64 = 500.0;
const SAMPLE_MOST: usize = 400;

/// A raised or sunk area (floor-areas.js): the floor it is cut in or stands on
#[derive(Clone, Debug, PartialEq)]
pub struct FloorArea {
    pub host: String,
    pub step: f64,
    pub edge: f64,
    pub host_top: f64,
    pub host_bottom: f64,
}
/// A floor whose top is on the ground (MW.1182)
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// 'high' | 'low' | 'mid'
    pub measure: String,
    pub above: f64,
    pub level_offset: f64,
    pub state: String,
}
/// A drawn floor as `readDrawnFloors` of 0.17.0 gives it and `writeFloorShape` takes it
#[derive(Clone, Debug, PartialEq)]
pub struct Floor {
    pub base: DrawnFloor,
    pub fa: Option<FloorArea>,
    pub frame: Option<Frame>,
    pub shape: Option<Shape>,
    pub ground: Option<Ground>,
    /// the file had GroundTop = false (written again as false)
    pub had_ground: bool,
    /// it had a type before this change
    pub had_type: bool,
}
impl Floor {
    /// a floor not yet in the file
    pub fn new(id: Id, storey: Option<Id>, points: Vec<Pt>) -> Floor {
        Floor {
            base: DrawnFloor {
                id,
                guid: String::new(),
                storey,
                points,
                kind: "concrete".into(),
                use_: "floor".into(),
                thickness: f64::NAN,
                offset: 0.0,
                area: 0.0,
                openings: Vec::new(),
                type_key: String::new(),
            },
            fa: None,
            frame: None,
            shape: None,
            ground: None,
            had_ground: false,
            had_type: false,
        }
    }
    fn shape_floor(&self, points: &[Pt]) -> ShapeFloor {
        ShapeFloor {
            points: points.to_vec(),
            openings: self.base.openings.iter().map(|o| o.points.clone()).collect(),
            fa: self.fa.is_some(),
            construction: self.frame.as_ref().map(|f| f.construction().to_string()),
            thickness: self.base.thickness,
            offset: self.base.offset,
            shape: self.shape.clone(),
        }
    }
}
/// `FLOOR_USES[use]` → (name key, IfcSlab PredefinedType)
pub fn floor_use(u: &str) -> (&'static str, &'static str) {
    match u {
        "landing" => ("model.fl.landing", "LANDING"),
        "roof" => ("model.fl.roof", "ROOF"),
        "balcony" => ("model.fl.balcony", "FLOOR"),
        "canopy" => ("model.fl.canopy", "USERDEFINED"),
        _ => ("model.fl.drawn", "FLOOR"),
    }
}
/// `say(key)` of outside-words.js: a language file that has the key wins, else the English kept in the code
pub fn say(key: &str) -> String {
    let english = match key {
        "model.fl.balcony" | "model.fl.use.balcony" => "Balcony",
        "model.fl.canopy" | "model.fl.use.canopy" => "Canopy",
        _ => "",
    };
    let t = tr::t(key, &[]);
    if t == key && !english.is_empty() { english.to_string() } else { t }
}
fn perim(p: &[Pt]) -> f64 {
    let mut s = 0.0;
    for (i, a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        s += cc_io_ifc::jsmath::hypot2(b[0] - a[0], b[1] - a[1]);
    }
    s
}
fn ccw(p: &[Pt]) -> Vec<Pt> {
    if area(p) < 0.0 { p.iter().rev().copied().collect() } else { p.to_vec() }
}
fn in_poly(p: Pt, poly: &[Pt]) -> bool {
    let mut c = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}
fn is_true(p: Option<&P>) -> bool {
    match p {
        Some(P::Bool(b)) => *b,
        None | Some(P::Undef | P::Null) => false,
        Some(x) => matches!(crate::js::lower(&x.string()).as_str(), "t" | ".t" | "t." | ".t." | "true"),
    }
}
fn num0(p: Option<&P>) -> f64 {
    let n = p.map_or(f64::NAN, P::number);
    if n.is_nan() || n == 0.0 { 0.0 } else { n }
}
/// `areaOf(w, id)`: a raised or sunk area's own set, or None
fn area_of(w: &mut W<'_>, id: Id) -> R<Option<FloorArea>> {
    let Some(p) = w.read_pset(id, AREA_PSET)? else { return Ok(None) };
    if !p.get("Host").is_some_and(P::truthy) {
        return Ok(None);
    }
    let mm = |k: &str| num0(p.get(k)) * w.unit_mm;
    Ok(Some(FloorArea {
        host: p.get("Host").map(P::string).unwrap_or_default(),
        step: mm("Step"),
        edge: mm("EdgeThickness"),
        host_top: mm("HostTop"),
        host_bottom: mm("HostBottom"),
    }))
}
/// `readDrawnFloors(w, storey)` of 0.17.0: the floors with their frame, shape, raised or sunk area and ground
pub fn read_floors(w: &mut W<'_>, storey: Option<Id>) -> R<Vec<Floor>> {
    let mut out = Vec::new();
    let mm = w.unit_mm;
    for base in read_drawn_floors(w, storey)? {
        let ps = w.read_pset(base.id, DRAWN_PSET)?.unwrap_or_default();
        let fa = area_of(w, base.id)?;
        let frame = if base.type_key.is_empty() { read_frame(w, base.id)? } else { None };
        let shape = read_shape(w, base.id)?;
        let (ground, had_ground) = match ps.get("GroundTop") {
            None | Some(P::Undef) => (None, false),
            Some(g) if !is_true(Some(g)) => (None, true),
            Some(_) => {
                let m = match ps.get("GroundMeasure") {
                    Some(x @ P::Str(_)) if GROUND_MEASURES.contains(&x.string().as_str()) => x.string(),
                    _ => "high".to_string(),
                };
                (
                    Some(Ground {
                        measure: m,
                        above: num0(ps.get("GroundAbove")) * mm,
                        level_offset: num0(ps.get("GroundLevelOffset")) * mm,
                        state: ps.get("GroundState").map(P::string).unwrap_or_default(),
                    }),
                    false,
                )
            }
        };
        out.push(Floor { base, fa, frame, shape, ground, had_ground, had_type: false });
    }
    Ok(out)
}
/// `edgeBands(f)`: the edge faces of a raised or sunk area: bands [z0, z1] between the two floors
pub fn edge_bands(f: &Floor) -> Vec<[f64; 2]> {
    let Some(fa) = &f.fa else { return Vec::new() };
    let (ab, at) = (f.base.offset - f.base.thickness, f.base.offset);
    let mut out = Vec::new();
    if ab - fa.host_bottom > 0.5 {
        out.push([fa.host_bottom, ab]);
    }
    if fa.host_top - at > 0.5 {
        out.push([at, fa.host_top]);
    }
    out
}
fn edge_items(w: &mut W<'_>, pts: &[Pt], f: &Floor) -> R<Vec<Id>> {
    let mut out = Vec::new();
    let e = f.fa.as_ref().filter(|a| a.edge > 0.0).map_or(25.0, |a| a.edge);
    for [z0, z1] in edge_bands(f) {
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let d = cc_io_ifc::jsmath::hypot2(b[0] - a[0], b[1] - a[1]);
            if d < 1.0 {
                continue;
            }
            let n = [-(b[1] - a[1]) / d * e, (b[0] - a[0]) / d * e];
            let p = w.profile(&[a, b, [b[0] + n[0], b[1] + n[1]], [a[0] + n[0], a[1] + n[1]]], None)?;
            out.push(w.extrude(p, z0, z1 - z0)?);
        }
    }
    Ok(out)
}
// ---------------------------------------------------------------------------------------------------------- on the ground (MW.1182)
fn centroid(p: &[Pt]) -> Pt {
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    for i in 0..p.len() {
        let (q, r) = (p[i], p[(i + 1) % p.len()]);
        let k = q[0] * r[1] - r[0] * q[1];
        a += k;
        x += (q[0] + r[0]) * k;
        y += (q[1] + r[1]) * k;
    }
    if a != 0.0 { [x / (3.0 * a), y / (3.0 * a)] } else { p[0] }
}
/// `groundSamples(points)`: where the ground is read under an outline: the corners, the edge middles and a grid about 500 mm apart inside, 400 points at most
pub fn ground_samples(points: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = points.to_vec();
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        out.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
    }
    let fold = |k: usize, f: fn(f64, f64) -> f64, init: f64| points.iter().fold(init, |m, p| f(m, p[k]));
    let (x0, x1, y0, y1) = (
        fold(0, crate::js::min, f64::INFINITY),
        fold(0, crate::js::max, f64::NEG_INFINITY),
        fold(1, crate::js::min, f64::INFINITY),
        fold(1, crate::js::max, f64::NEG_INFINITY),
    );
    let room = crate::js::max(1.0, SAMPLE_MOST as f64 - out.len() as f64);
    let mut step = SAMPLE_STEP;
    while (((x1 - x0) / step).floor() + 1.0) * (((y1 - y0) / step).floor() + 1.0) > room {
        step *= 1.2;
    }
    let mut x = x0 + step / 2.0;
    while x < x1 {
        let mut y = y0 + step / 2.0;
        while y < y1 {
            if in_poly([x, y], points) {
                out.push([x, y]);
            }
            y += step;
        }
        x += step;
    }
    out.truncate(SAMPLE_MOST);
    out
}
/// `groundUnder(points, measure, ground)`: the ground height under an outline as `measure` asks, from the level; None where no sample found ground
pub fn ground_under(points: &[Pt], measure: &str, ground: &dyn Fn(f64, f64) -> Option<f64>) -> Option<f64> {
    let hit: Vec<(Pt, f64)> =
        ground_samples(points).into_iter().filter_map(|p| ground(p[0], p[1]).filter(|z| z.is_finite()).map(|z| (p, z))).collect();
    if hit.is_empty() {
        return None;
    }
    if measure == "low" {
        return Some(hit.iter().fold(f64::INFINITY, |m, x| crate::js::min(m, x.1)));
    }
    if measure != "mid" {
        return Some(hit.iter().fold(f64::NEG_INFINITY, |m, x| crate::js::max(m, x.1)));
    }
    let c = centroid(points);
    if let Some(at) = ground(c[0], c[1]).filter(|z| z.is_finite()) {
        return Some(at);
    }
    let d = |p: Pt| cc_io_ifc::jsmath::hypot2(p[0] - c[0], p[1] - c[1]);
    let mut best = hit[0];
    for h in &hit[1..] {
        if !(d(best.0) <= d(h.0)) {
            best = *h;
        }
    }
    Some(best.1)
}
/// What `groundTop` answers: the top and the state
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub offset: f64,
    pub state: &'static str,
}
/// `groundTop(w, f)`: the top a floor on the ground should have, or None (the ground cannot be read now: keep it)
pub fn ground_top(w: &mut W<'_>, f: &Floor) -> R<Option<Fit>> {
    let storey = match f.base.storey {
        Some(s) => Some(s),
        None => w.storey_of()?.get(&id_key(f.base.id)).copied(),
    };
    let Some(ground) = ground_lookup(w, storey)? else {
        let has = read_terrain(w).is_ok_and(|t| t.is_some());
        return Ok(if has { None } else { Some(Fit { offset: f.base.offset, state: "noground" }) });
    };
    let Some(g) = &f.ground else { return Err(JsErr("TypeError: Cannot read properties of undefined (reading 'measure')".into())) };
    Ok(Some(match ground_under(&f.base.points, &g.measure, &*ground) {
        None => Fit { offset: f.base.offset, state: "noground" },
        Some(z) => Fit { offset: crate::js::round((z + g.above) * 100.0) / 100.0, state: "ok" },
    }))
}
/// `gapUnderCorner(w, f)`: how far the ground lies below the underside at the corner where it is lowest (negative: the floor is that far in the ground); None outside the ground
pub fn gap_under_corner(w: &mut W<'_>, f: &Floor) -> R<Option<f64>> {
    let Some(ground) = ground_lookup(w, f.base.storey)? else { return Ok(None) };
    let zs: Vec<f64> = f.base.points.iter().filter_map(|p| ground(p[0], p[1]).filter(|z| z.is_finite())).collect();
    Ok(if zs.is_empty() {
        None
    } else {
        Some(f.base.offset - f.base.thickness - zs.iter().fold(f64::INFINITY, |m, z| crate::js::min(m, *z)))
    })
}
/// `rebuildFloorsOnGround(w)`: floors whose top is on the ground are set again after the ground or a pad changed → how many moved. `headroom` is
/// `syncHeadroomCuts` of stair-ramp-cuts.js (the host's), run after the floors moved.
pub fn rebuild_floors_on_ground(w: &mut W<'_>, headroom: Option<&mut dyn FnMut(&mut W<'_>) -> R<()>>) -> R<usize> {
    let Ok(list) = read_floors(w, None) else { return Ok(0) };
    let mut n = 0;
    for f in list.iter().filter(|f| f.ground.is_some()) {
        let r = ground_top(w, f)?;
        let state = f.ground.as_ref().map_or("", |g| g.state.as_str());
        let Some(r) = r else { continue };
        if (r.offset - f.base.offset).abs() < 0.01 && r.state == state {
            continue;
        }
        write_floor_shape(w, f)?;
        n += 1;
    }
    if n > 0 {
        sync_floor_falls(w)?;
        if let Some(h) = headroom {
            h(w)?;
        }
    }
    Ok(n)
}
fn rule_json(w: &mut W<'_>) -> Option<Rule> {
    let r = rule_of(w, "floor")?;
    Some(Rule { min_area: r.get("minArea").and_then(J::as_f64).unwrap_or(f64::NAN), inclusive: r.get("inclusive").and_then(J::as_bool) })
}
/// `cutSpan(f, solid)`: from where and how far an opening's solid reaches: through the whole slab, a shaped one too
pub fn cut_span(f: &Floor, solid: Option<&crate::floor_shape::Solid>) -> (f64, f64) {
    let (lo, hi) = match solid {
        Some(s) => (crate::js::min(f.base.offset - f.base.thickness, s.z_min - f.base.thickness), crate::js::max(f.base.offset, s.z_max)),
        None => (f.base.offset - f.base.thickness, f.base.offset),
    };
    (lo - 10.0, hi - lo + 20.0)
}
/// `writeFloorShape(w, f)`: shape, quantities and sets of a drawn floor (its openings' shapes follow its thickness)
pub fn write_floor_shape(w: &mut W<'_>, f0: &Floor) -> R<()> {
    let mut f = f0.clone();
    if !(f.base.thickness >= 10.0) {
        return Err(key_err("model.err.fl.thick"));
    }
    let pts = ccw(&f.base.points);
    let mut fit: Option<Fit> = None;
    if f.ground.is_some() && f.fa.is_none() {
        fit = ground_top(w, &f)?;
        if let Some(t) = &fit {
            f.base.offset = t.offset;
        }
    }
    let fr: Option<Frame> = if f.fa.is_some() || !f.base.type_key.is_empty() { None } else { f.frame.clone() };
    let holes0: Vec<Vec<Pt>> = f.base.openings.iter().map(|h| ccw(&h.points)).collect();
    // MW.1655: a slab shaped by points is one triangulated body in place of the extrusion; a changed outline keeps what still lies on it
    let mut shape: Option<Shape> = None;
    let mut solid = None;
    if let Some(sh) = &f.shape
        && cannot_shape(&f.shape_floor(&f.base.points)).is_none()
    {
        let g = f.shape_floor(&pts);
        let s = carry_shape(sh, &sh.rings, &g);
        let clean = check_shape(&s, &g).map_err(|e| key_err(&e.key))?;
        solid = solid_of(&ShapeFloor { shape: Some(clean.clone()), ..g });
        shape = Some(clean);
    }
    let (offset, thickness) = (f.base.offset, f.base.thickness);
    if let Some(sol) = &solid {
        let mesh = crate::arch_floor_falls::Mesh { points: sol.points.clone(), tris: sol.tris.clone() };
        let (item, ty) = body_item(w, &mesh)?;
        let r = w.rep("body", "Body", ty, &[item])?;
        w.set_shape(f.base.id, &[r])?;
    } else {
        let mut items = match &fr {
            Some(frame) => frame_items(w, &pts, &holes0, offset, thickness, frame)?,
            None => {
                let p = w.profile(&pts, None)?;
                vec![w.extrude(p, offset - thickness, thickness)?]
            }
        };
        items.extend(edge_items(w, &pts, &f)?);
        let r = w.rep("body", "Body", "SweptSolid", &items)?;
        w.set_shape(f.base.id, &[r])?;
    }
    let mut rings: Vec<Vec<Pt>> = vec![pts.clone()];
    rings.extend(holes0.iter().cloned());
    write_shape(w, f.base.id, shape.as_ref(), &rings)?;
    write_frame(w, f.base.id, &pts, &holes0, thickness, fr.as_ref())?;
    if f.fa.is_some() {
        let band: f64 = edge_bands(&f).iter().fold(0.0, |s, b| s + b[1] - b[0]);
        w.upsert_pset(f.base.id, AREA_PSET, &[row("EdgeFaceArea", "IFCAREAMEASURE", P::Num(round_d6(perim(&pts) * band / 1e6)))])?;
    }
    let a = area(&pts).abs();
    let hole_areas: Vec<f64> = f.base.openings.iter().map(|h| area(&h.points).abs()).collect();
    let rule = rule_json(w);
    let h_area = outline_area(a, &hole_areas, rule.as_ref()).deductions;
    let q = |n: &str, k: &'static str, v: f64| -> (String, &'static str, f64) { (n.to_string(), k, v) };
    w.upsert_qto(
        f.base.id,
        "Qto_SlabBaseQuantities",
        &[
            q("Width", "length", thickness),
            q("Perimeter", "length", perim(&pts)),
            q("GrossArea", "area", a),
            q("NetArea", "area", a - h_area),
            q("GrossVolume", "volume", solid.as_ref().map_or(a * thickness, |s| s.gross_volume)),
            q("NetVolume", "volume", solid.as_ref().map_or((a - h_area) * thickness, |s| s.volume)),
        ],
    )?;
    let u = |w: &W<'_>, v: f64| P::Num(round6(w.u(v)));
    let pts_file: Vec<Pt> = pts.iter().map(|p| [w.u(p[0]), w.u(p[1])]).collect();
    let mut rows = vec![
        row("Points", "IFCTEXT", P::s(&pts_text(&pts_file))),
        row("Kind", "IFCLABEL", P::s(&f.base.kind)),
        row("Use", "IFCLABEL", P::s(&f.base.use_)),
        row("Thickness", "IFCPOSITIVELENGTHMEASURE", u(w, thickness)),
        row("Offset", "IFCLENGTHMEASURE", u(w, offset)),
    ];
    if !f.base.type_key.is_empty() || f.had_type {
        rows.push(row("TypeKey", "IFCIDENTIFIER", P::s(&f.base.type_key)));
    }
    match (&f.ground, f.fa.is_none()) {
        (Some(g), true) => {
            rows.push(row("GroundTop", "IFCBOOLEAN", P::Bool(true)));
            rows.push(row("GroundMeasure", "IFCLABEL", P::s(&g.measure)));
            rows.push(row("GroundAbove", "IFCLENGTHMEASURE", u(w, if g.above.is_nan() { 0.0 } else { g.above })));
            rows.push(row("GroundLevelOffset", "IFCLENGTHMEASURE", u(w, if g.level_offset.is_nan() { 0.0 } else { g.level_offset })));
            let state = fit
                .as_ref()
                .map(|t| t.state.to_string())
                .or_else(|| Some(g.state.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "ok".into());
            rows.push(row("GroundState", "IFCLABEL", P::s(&state)));
        }
        _ if f.had_ground => rows.push(row("GroundTop", "IFCBOOLEAN", P::Bool(false))),
        _ => {}
    }
    w.upsert_pset(f.base.id, DRAWN_PSET, &rows)?;
    let (cut0, cut_h) = cut_span(&f, solid.as_ref());
    for h in &f.base.openings {
        let p = w.profile(&ccw(&h.points), None)?;
        let ex = w.extrude(p, cut0, cut_h)?;
        let r = w.rep("body", "Body", "SweptSolid", &[ex])?;
        w.set_shape(h.id, &[r])?;
    }
    if let Some(s) = &solid {
        w.upsert_pset(
            f.base.id,
            "CadCraft_SlabShapeSizes",
            &[row("Thinnest", "IFCPOSITIVELENGTHMEASURE", u(w, s.thinnest)), row("Thickest", "IFCPOSITIVELENGTHMEASURE", u(w, s.thickest))],
        )?;
    }
    Ok(())
}
fn round_d6(v: f64) -> f64 {
    crate::draw::writer::round_d(v, 6)
}
/// `writeOpening(w, f, points, guid)` (DOME.13): an opening element in the floor, its outline swept through the whole slab → its id
pub fn write_opening(w: &mut W<'_>, f: &Floor, points: &[Pt], guid: Option<&str>) -> R<Id> {
    let host = w.must(f.base.id)?.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: no placement".into()))?;
    let ax = w.axis3(0.0, 0.0, 0.0, 0.0)?;
    let opl = w.make("IFCLOCALPLACEMENT", vec![JV::H(host), JV::H(ax)])?;
    let g = match guid.filter(|g| !g.is_empty()) {
        Some(g) => g.to_string(),
        None => w.guid().val_str().unwrap_or_default(),
    };
    let oh = w.owner_history();
    let name = w.l(&tr::t("model.fl.opening", &[]));
    let mut args = vec![JV::s(&g), oh, name, JV::Null, JV::Null, JV::H(opl), JV::Null, JV::Null];
    if w.v4 {
        args.push(JV::e("OPENING"));
    }
    let oid = w.make("IFCOPENINGELEMENT", args)?;
    let solid = if f.shape.is_some() && cannot_shape(&f.shape_floor(&f.base.points)).is_none() {
        solid_of(&f.shape_floor(&f.base.points))
    } else {
        None
    };
    let (cut0, cut_h) = cut_span(f, solid.as_ref());
    let p = w.profile(&ccw(points), None)?;
    let ex = w.extrude(p, cut0, cut_h)?;
    let r = w.rep("body", "Body", "SweptSolid", &[ex])?;
    w.set_shape(oid, &[r])?;
    let g2 = w.guid();
    let oh2 = w.owner_history();
    w.make("IFCRELVOIDSELEMENT", vec![g2, oh2, JV::Null, JV::Null, JV::H(f.base.id), JV::H(oid)])?;
    let pf: Vec<Pt> = points.iter().map(|q| [w.u(q[0]), w.u(q[1])]).collect();
    w.upsert_pset(oid, OPENING_PSET, &[row("Points", "IFCTEXT", P::s(&pts_text(&pf)))])?;
    Ok(oid)
}
/// What `placeDrawnFloor` takes (`{ storey, points, kind, use, thickness, offset, guid, typeKey, frame, ground, shape }`)
#[derive(Clone, Debug)]
pub struct FloorSpec {
    pub storey: String,
    pub points: Vec<Pt>,
    pub kind: String,
    pub use_: String,
    pub thickness: f64,
    pub offset: f64,
    pub guid: Option<String>,
    pub type_key: Option<String>,
    pub frame: Option<J>,
    pub ground: Option<Ground>,
    pub shape: Option<Shape>,
}
impl Default for FloorSpec {
    fn default() -> Self {
        FloorSpec {
            storey: String::new(),
            points: Vec::new(),
            kind: "concrete".into(),
            use_: "floor".into(),
            thickness: f64::NAN,
            offset: 0.0,
            guid: None,
            type_key: None,
            frame: None,
            ground: None,
            shape: None,
        }
    }
}
/// What `writeDrawnFloor` gives back
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: Id,
    pub ids: Vec<Id>,
    pub made: Vec<(String, Id)>,
}
/// `writeDrawnFloor(w, spec)`: the writer-level body of placeDrawnFloor (D8.3 Copy uses it inside its own op)
pub fn write_drawn_floor(w: &mut W<'_>, spec: &FloorSpec) -> R<Placed> {
    if let Some(pr) = poly_problem(Some(&spec.points)) {
        return Err(key_err(pr));
    }
    let storey = w.by_guid(&spec.storey)?.ok_or_else(|| key_err("model.err.nolevel"))?;
    let k = FLOOR_KINDS.iter().find(|x| x.0 == spec.kind).copied().unwrap_or(FLOOR_KINDS[1]);
    let t = if spec.thickness > 0.0 { spec.thickness } else { k.1 };
    let st_place = w.must(storey)?.a("ObjectPlacement").href();
    let g = w.gid(spec.guid.as_deref());
    let use_ = use_of(Some(&spec.use_));
    let (name_key, predefined) = floor_use(&use_);
    let name = w.l(&say(name_key));
    let oh = w.owner_history();
    let lp = w.place_at(st_place, 0.0, 0.0, 0.0, 0.0)?;
    let gj = w.gid_jv(&g);
    let id = w.make("IFCSLAB", vec![gj, oh, name.clone(), JV::Null, name, JV::H(lp), JV::Null, JV::Null, JV::e(predefined)])?;
    w.note_guid(&g, id);
    w.contain(id, storey)?;
    let ty = match spec.type_key.as_deref().filter(|k| !k.is_empty()) {
        Some(key) => Some(assign_type(w, id, "floor", key)?),
        None => None,
    };
    if ty.is_none() {
        let m = w.material(&tr::t(&format!("model.mat.{}", k.2), &[]))?;
        w.associate_material(id, m)?;
    }
    w.upsert_pset(
        id,
        "Pset_SlabCommon",
        &[row("IsExternal", "IFCBOOLEAN", P::Bool(use_ == "roof")), row("LoadBearing", "IFCBOOLEAN", P::Bool(true))],
    )?;
    let mut f = Floor::new(id, Some(storey), spec.points.clone());
    f.base.kind = k.0.to_string();
    f.base.use_ = use_;
    f.base.thickness = ty.as_ref().map_or(t, type_total);
    f.base.offset = spec.offset;
    f.base.type_key = spec.type_key.clone().unwrap_or_default();
    f.frame = spec.frame.as_ref().and_then(clean_frame);
    f.ground = spec.ground.clone();
    f.shape = spec.shape.clone();
    write_floor_shape(w, &f)?;
    Ok(Placed { id, ids: vec![id], made: vec![(g, id)] })
}
/// `placeDrawnFloor(spec)` as an op
pub fn place_drawn_floor(w: &mut W<'_>, ctx: &mut Ctx<'_>, spec: &FloorSpec) -> R<Placed> {
    op(w, ctx, |w, _| write_drawn_floor(w, spec))
}
fn write_opening_points(w: &mut W<'_>, nf: &Floor) -> R<()> {
    for h in &nf.base.openings {
        let pf: Vec<Pt> = ccw(&h.points).iter().map(|q| [w.u(q[0]), w.u(q[1])]).collect();
        w.upsert_pset(h.id, OPENING_PSET, &[row("Points", "IFCTEXT", P::s(&pts_text(&pf)))])?;
    }
    Ok(())
}
fn moved(f: &Floor, pt: &dyn Fn(Pt) -> Pt) -> Floor {
    let mut nf = f.clone();
    nf.base.points = f.base.points.iter().map(|q| pt(*q)).collect();
    nf.base.openings =
        f.base.openings.iter().map(|h| FloorOpening { points: h.points.iter().map(|q| pt(*q)).collect(), ..h.clone() }).collect();
    nf
}
/// `xformDrawnFloor(w, f, pt)` (FX.716): turn or mirror a drawn floor and its openings in place (`pt` maps a plan point)
pub fn xform_drawn_floor(w: &mut W<'_>, f: &Floor, pt: &dyn Fn(Pt) -> Pt) -> R<()> {
    let nf = moved(f, pt);
    write_floor_shape(w, &nf)?;
    write_opening_points(w, &nf)
}
/// `shiftDrawnFloor(w, f, dx, dy)` (D8.3 Move): move a drawn floor and its openings by (dx, dy) mm
pub fn shift_drawn_floor(w: &mut W<'_>, f: &Floor, dx: f64, dy: f64) -> R<()> {
    let nf = moved(f, &|q| [q[0] + dx, q[1] + dy]);
    write_floor_shape(w, &nf)?;
    write_opening_points(w, &nf)
}
/// What `changeDrawnFloor` overrides (a key the caller left out stays)
#[derive(Clone, Debug, Default)]
pub struct FloorChange {
    pub kind: Option<String>,
    pub use_: Option<String>,
    pub thickness: Option<f64>,
    pub offset: Option<f64>,
    pub points: Option<Vec<Pt>>,
    /// '' takes the type off
    pub type_key: Option<String>,
    /// Some(Some(..)) puts the top on the ground (the given parts over what it had), Some(None) takes it off
    pub ground: Option<Option<GroundChange>>,
    pub frame: Option<Option<Frame>>,
    pub shape: Option<Option<Shape>>,
}
/// `{ measure, above }` of a ground change
#[derive(Clone, Debug, Default)]
pub struct GroundChange {
    pub measure: Option<String>,
    pub above: Option<f64>,
    pub level_offset: Option<f64>,
}
/// `changeDrawnFloorIn(w, guid, c)`: the writer-level body of changeDrawnFloor → the floor's id
pub fn change_drawn_floor_in(w: &mut W<'_>, guid: &str, c: &FloorChange) -> R<Id> {
    let f = read_floors(w, None)?.into_iter().find(|x| x.base.guid == guid).ok_or_else(|| key_err("model.err.fl.none"))?;
    let mut nf = f.clone();
    nf.had_type = !f.base.type_key.is_empty();
    if let Some(v) = &c.kind {
        nf.base.kind = v.clone();
    }
    if let Some(v) = &c.use_ {
        nf.base.use_ = v.clone();
    }
    if let Some(v) = c.thickness {
        nf.base.thickness = v;
    }
    if let Some(v) = c.offset {
        nf.base.offset = v;
    }
    if let Some(v) = &c.points {
        nf.base.points = v.clone();
    }
    if let Some(v) = &c.type_key {
        nf.base.type_key = v.clone();
    }
    if let Some(v) = &c.frame {
        nf.frame = v.clone();
    }
    if let Some(v) = &c.shape {
        nf.shape = v.clone();
    }
    // MW.1182: c.ground = { measure, above } puts the top on the ground (the typed top is kept for the way back), null takes it off
    if let Some(g) = &c.ground {
        match g {
            Some(g) => {
                let have = f.ground.clone().unwrap_or(Ground {
                    measure: "high".into(),
                    above: 0.0,
                    level_offset: f.base.offset,
                    state: String::new(),
                });
                nf.ground = Some(Ground {
                    measure: g.measure.clone().unwrap_or(have.measure),
                    above: g.above.unwrap_or(have.above),
                    level_offset: g.level_offset.unwrap_or(have.level_offset),
                    state: String::new(),
                });
            }
            None => {
                if let Some(old) = &f.ground {
                    nf.ground = None;
                    nf.had_ground = true;
                    if !c.offset.is_some_and(f64::is_finite) {
                        nf.base.offset = old.level_offset;
                    }
                }
            }
        }
    }
    // BK.24: a type swap keeps the floor (outline, openings, GlobalId); '' takes the type off; a typed floor's thickness is its type's
    match &c.type_key {
        Some(k) if !k.is_empty() => nf.base.thickness = type_total(&assign_type(w, f.base.id, "floor", k)?),
        Some(_) => release_type(w, f.base.id)?,
        None if !f.base.type_key.is_empty() => nf.base.thickness = f.base.thickness,
        None => {}
    }
    if let Some(pts) = &c.points {
        if let Some(pr) = poly_problem(Some(pts)) {
            return Err(key_err(pr));
        }
        if !f.base.openings.iter().all(|h| inside(pts, &h.points)) {
            return Err(key_err("model.err.fl.hole"));
        }
    }
    if let Some(u) = c.use_.as_deref().filter(|u| !u.is_empty() && *u != f.base.use_)
        && true
    {
        let u = use_of(Some(u));
        nf.base.use_ = u.clone();
        let (name_key, predefined) = floor_use(&u);
        let mut l = w.touch(f.base.id)?;
        l.set("PredefinedType", JV::e(predefined));
        let name = w.l(&say(name_key));
        l.set("Name", name.clone());
        l.set("ObjectType", name);
        w.write(&mut l)?;
        if u == "roof" || f.base.use_ == "roof" {
            w.upsert_pset(f.base.id, "Pset_SlabCommon", &[row("IsExternal", "IFCBOOLEAN", P::Bool(u == "roof"))])?;
        }
    }
    if let Some(kind) = c.kind.as_deref().filter(|k| !k.is_empty() && *k != f.base.kind) {
        let k = FLOOR_KINDS.iter().find(|x| x.0 == kind).copied().unwrap_or(FLOOR_KINDS[1]);
        if let Some((rel, _)) = w.material_rel(f.base.id)? {
            let m = w.material(&tr::t(&format!("model.mat.{}", k.2), &[]))?;
            let mut r = w.touch(rel)?;
            r.set("RelatingMaterial", JV::H(m));
            w.write(&mut r)?;
        }
    }
    if nf.shape.is_some()
        && let Some(no) = cannot_shape(&nf.shape_floor(&nf.base.points))
    {
        return Err(key_err(no));
    }
    write_floor_shape(w, &nf)?;
    Ok(f.base.id)
}
/// `changeDrawnFloor(guid, ch)` as an op
pub fn change_drawn_floor(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, c: &FloorChange) -> R<Id> {
    op(w, ctx, |w, _| change_drawn_floor_in(w, guid, c))
}
/// `addFloorOpening(guid, points)` inside an open writer (`og`: the opening's GlobalId, handed out once across a redo) → the floor's id
pub fn add_floor_opening_in(w: &mut W<'_>, guid: &str, pts: &[Pt], og: &mut Option<String>) -> R<Id> {
    let f = read_floors(w, None)?.into_iter().find(|x| x.base.guid == guid).ok_or_else(|| key_err("model.err.fl.none"))?;
    if poly_problem(Some(pts)).is_some() {
        return Err(key_err("model.err.fl.shape"));
    }
    if !inside(&f.base.points, pts)
        || f.base.openings.iter().any(|h| pts.iter().any(|q| in_poly(*q, &h.points)) || h.points.iter().any(|q| in_poly(*q, pts)))
    {
        return Err(key_err("model.err.fl.hole"));
    }
    if og.is_none() {
        *og = Some(w.guid().val_str().unwrap_or_default());
    }
    write_opening(w, &f, pts, og.as_deref())?;
    let again = read_floors(w, None)?
        .into_iter()
        .find(|x| x.base.guid == guid)
        .ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined".into()))?;
    write_floor_shape(w, &again)?;
    Ok(f.base.id)
}
/// `addFloorOpening` as an op
pub fn add_floor_opening(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, pts: &[Pt]) -> R<Id> {
    let mut og = None;
    op(w, ctx, |w, _| add_floor_opening_in(w, guid, pts, &mut og))
}
/// `removeFloorOpenings(guids)` inside an open writer → the floors that lost one
pub fn remove_floor_openings_in(w: &mut W<'_>, guids: &[String]) -> R<Vec<Id>> {
    let mut gone: Vec<Id> = Vec::new();
    for g in guids {
        let found = match w.by_guid(g)? {
            Some(id) => Some(id),
            None => read_floors(w, None)?.iter().flat_map(|f| f.base.openings.iter()).find(|o| &o.guid == g).map(|o| o.id),
        };
        if let Some(id) = found {
            gone.push(id);
        }
    }
    let hosts: Vec<Floor> = read_floors(w, None)?
        .into_iter()
        .filter(|f| f.base.openings.iter().any(|o| gone.iter().any(|g| id_key(*g) == id_key(o.id))))
        .collect();
    if !gone.is_empty() {
        w.drop_product(&gone)?;
    }
    for f in &hosts {
        let again = read_floors(w, None)?
            .into_iter()
            .find(|x| x.base.guid == f.base.guid)
            .ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined".into()))?;
        write_floor_shape(w, &again)?;
    }
    Ok(hosts.iter().map(|f| f.base.id).collect())
}
/// `removeFloorOpenings` as an op
pub fn remove_floor_openings(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<Vec<Id>> {
    op(w, ctx, |w, _| remove_floor_openings_in(w, guids))
}
/// `removeDrawnFloors(guids)` inside an open writer
pub fn remove_drawn_floors_in(w: &mut W<'_>, guids: &[String]) -> R<()> {
    let list: Vec<Id> = read_floors(w, None)?
        .iter()
        .filter(|f| guids.contains(&f.base.guid))
        .flat_map(|f| std::iter::once(f.base.id).chain(f.base.openings.iter().map(|o| o.id)))
        .collect();
    if !list.is_empty() {
        w.drop_product(&list)?;
    }
    Ok(())
}
/// `removeDrawnFloors` as an op
pub fn remove_drawn_floors(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<()> {
    op(w, ctx, |w, _| remove_drawn_floors_in(w, guids))
}
/// `removeDrawn(guids)`: walls (with their doors and windows), doors, windows and floors drawn by outline, by GlobalId; any other GlobalId is left alone. One undo step.
pub fn remove_drawn(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<()> {
    op(w, ctx, |w, ctx| remove_drawn_in(w, ctx, guids))
}
/// The body of [`remove_drawn`] without `op`'s frame
pub fn remove_drawn_in(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<()> {
    let floors: Vec<Floor> = read_floors(w, None)?.into_iter().filter(|f| guids.contains(&f.base.guid)).collect();
    if !floors.is_empty() {
        let list: Vec<Id> = floors.iter().flat_map(|f| std::iter::once(f.base.id).chain(f.base.openings.iter().map(|o| o.id))).collect();
        w.drop_product(&list)?;
    }
    let all = crate::draw::wall_model::read_model_walls(w, None)?;
    let walls: Vec<String> = all.iter().filter(|x| guids.contains(&x.base.guid)).map(|x| x.base.guid.clone()).collect();
    let openings: Vec<String> = crate::draw::openings17::read_openings(w, None, &all)?
        .into_iter()
        .filter(|o| guids.contains(&o.guid) && !walls.contains(&o.wall_guid))
        .map(|o| o.guid)
        .collect();
    let mut storeys: Vec<Option<Id>> = Vec::new();
    let mut hosts: Vec<String> = Vec::new();
    if !openings.is_empty() {
        for g in crate::draw::openings17::delete_openings(w, &openings)? {
            if !hosts.contains(&g) {
                hosts.push(g);
            }
        }
    }
    if !walls.is_empty() {
        for s in crate::draw::wall_write::delete_walls(w, &walls)? {
            if !storeys.contains(&Some(s)) {
                storeys.push(Some(s));
            }
        }
    }
    let left = crate::draw::wall_model::read_model_walls(w, None)?;
    for g in &hosts {
        if let Some(x) = left.iter().find(|y| &y.base.guid == g)
            && !storeys.contains(&x.base.storey)
        {
            storeys.push(x.base.storey);
        }
    }
    let _ = read_levels;
    settle(w, ctx, &storeys, Some(&hosts))
}
