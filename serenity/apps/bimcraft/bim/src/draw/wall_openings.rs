//! wall-shape.js (BimCraft 0.17.0), the wall openings and the shape ops: a hole through a wall with no door or window
//! (`readWallOpenings`, `putOpening`, `addWallOpening`, `changeWallOpening`, `removeWallOpenings`, `openingToElement`,
//! `elementsToOpenings`, the head / reveal / lintel writers `writeOpeningBody`, `writeExtras`, `writeLintel`), the Shape op
//! (`setWallShape`, `setWallShapeIn`, `setWallsShape`), the base of a wall on the ground (`groundBottom`, `applyOnGround`,
//! `readBaseOnGround`, `setWallBaseOnGround`, `rebuildWallBasesOnGround`), the copy of a wall's shape and openings
//! (`copyShape`) and the Shape hook `afterMove`.
//!
//! The ops are given as `*_inner` functions (the body of the JavaScript `op(fn)`, without `op`'s follow-ups) and as wrappers that run
//! them inside [`crate::draw::wall_ops::op`].

use cc_io_ifc::model::Id;

use crate::api::{JsErr, R};
use crate::draw::arc_write::head_body;
use crate::draw::m::{self, V2};
use crate::draw::opening_heads::{Head, RawHead, SHAPE_PSET, clean_head, head_problem, raw_of, read_head};
use crate::draw::openings::{NewOpening, add_opening, delete_openings, door_types, read_openings, window_types};
use crate::draw::tr::t0;
use crate::draw::wall_geom::{Profile, Shape, check_profile};
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::wall_outlines::{arc_of, host_frame, host_offset, opening_cut};
use crate::draw::wall_shape_write::{OPENING_PSET, WALL_OPENING, read_shape};
use crate::draw::wall_taper::{TaperRow, taper_faces, taper_of};
use crate::draw::wall_write::regen_walls;
use crate::draw::walls::WALL_PSET;
use crate::draw::writer::{W, key_err, round6, row};
use crate::pin_core::pin_guard_props;
use crate::wapi::{JV, P};

pub const LINTEL_PSET: &str = "CadCraft_Lintel";
/// The opening box stands this far out of each wall face, so the cut always goes through.
const PROUD: f64 = 10.0;
/// The step of a stepped base on the ground (mm).
pub const GROUND_STEP: f64 = 200.0;

/// The reveal of an opening: its finish and depth (mm; `None` = not set).
#[derive(Clone, Debug, PartialEq)]
pub struct Reveal {
    pub finish: String,
    pub depth: Option<f64>,
}
/// The lintel over an opening (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Lintel {
    pub height: f64,
    pub bearing: f64,
    pub material: String,
    pub guid: String,
}
/// What an opening is made from: its box and, when given, a head, a reveal and a lintel. A missing number is NaN.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenSpec {
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    pub head: Option<RawHead>,
    pub reveal: Option<Reveal>,
    pub lintel: Option<Lintel>,
}
impl Default for OpenSpec {
    fn default() -> Self {
        OpenSpec { offset: f64::NAN, width: f64::NAN, height: f64::NAN, sill: f64::NAN, head: None, reveal: None, lintel: None }
    }
}
/// A wall opening as `readWallOpenings` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct WallOpening {
    pub id: Id,
    pub guid: String,
    pub wall: Id,
    pub wall_guid: String,
    pub storey: Option<Id>,
    /// the opening's placement
    pub lp: Id,
    pub s: OpenSpec,
    pub through: Option<f64>,
    /// MW.1653: the GlobalId of the host opening a repeated opening comes from
    pub from: Option<String>,
}

fn fail(key: &str) -> JsErr {
    key_err(key)
}

/// The wall as the taper helpers read it.
pub fn taper_row(wall: &ModelWall) -> TaperRow {
    TaperRow {
        a: wall.base.a,
        b: wall.base.b,
        t: wall.base.t,
        len: Some(wall.base.len),
        ts: wall.ts,
        te: wall.te,
        fix: wall.fix.map(str::to_string),
        justification: Some(wall.justification.to_string()),
        ext_side: Some(wall.base.ext_side.clone()),
    }
}
/// `taperOf(wall) ? Math.max(...Object.values(taperFaces(wall)).map(Math.abs)) : wall.t / 2`
fn half_through(wall: &ModelWall) -> f64 {
    let row = taper_row(wall);
    if taper_of(&row).is_some()
        && let Some(f) = taper_faces(&row)
    {
        return [f.yl0, f.yl1, f.yr0, f.yr1].iter().fold(f64::NEG_INFINITY, |a, v| m::max(a, v.abs()));
    }
    wall.base.t / 2.0
}

/// `dropOwnPset(w, id, name)` (model-openings.js): take a property set of ours off an element, with its lines.
pub fn drop_own_pset(w: &mut W<'_>, id: Id, name: &str) -> R<()> {
    let Some((def, rel, line)) = w.def_named(id, name)? else { return Ok(()) };
    let props = line.a("HasProperties").hrefs();
    w.touch(rel)?;
    w.api.delete(rel);
    w.drop_tree(def)?;
    for p in props {
        w.drop_tree(p)?;
    }
    w.clear_defs();
    Ok(())
}

/// What an opening carries besides its box (CadCraft_OpeningShape): head, reveal, lintel, and how far it goes through the wall.
fn read_extras(w: &mut W<'_>, id: Id) -> R<(Option<RawHead>, Option<Reveal>, Option<Lintel>, Option<f64>)> {
    let Some(ps) = w.read_pset(id, SHAPE_PSET)? else { return Ok((None, None, None, None)) };
    let um = w.unit_mm;
    let mm = |v: Option<&P>| -> Option<f64> {
        match v {
            None | Some(P::Undef) | Some(P::Null) => None,
            Some(p) => Some(m::round(p.number() * um * 1e6) / 1e6),
        }
    };
    let head = read_head(w, id)?.map(|h: Head| raw_of(&h));
    let reveal = ps.get("RevealFinish").filter(|p| p.truthy()).map(|f| Reveal { finish: f.string(), depth: mm(ps.get("RevealDepth")) });
    let lintel = ps.get("LintelHeight").filter(|p| p.truthy()).map(|_| Lintel {
        height: mm(ps.get("LintelHeight")).unwrap_or(f64::NAN),
        bearing: mm(ps.get("LintelBearing")).filter(|b| *b != 0.0 && !b.is_nan()).unwrap_or(0.0),
        material: ps.get("LintelMaterial").filter(|p| p.truthy()).map(P::string).unwrap_or_default(),
        guid: ps.get("Lintel").filter(|p| p.truthy()).map(P::string).unwrap_or_default(),
    });
    Ok((head, reveal, lintel, mm(ps.get("Through"))))
}

/// `readWallOpenings(w, walls)`
pub fn read_wall_openings(w: &mut W<'_>, walls: &[ModelWall]) -> R<Vec<WallOpening>> {
    let mut out = Vec::new();
    let host = w.host_index()?;
    for id in w.ids("IFCOPENINGELEMENT") {
        let Some(ps) = w.read_pset(id, OPENING_PSET)? else { continue };
        if ps.get("Kind").and_then(P::as_str).as_deref() != Some(WALL_OPENING) {
            continue;
        }
        let Some(wall) = host.void_host.get(&cc_io_ifc::model::id_key(id)).and_then(|h| walls.iter().find(|x| x.base.id == *h)) else {
            continue;
        };
        let line = w.must(id)?;
        let lp = line.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: ObjectPlacement".into()))?;
        let mx = w.rel_matrix(wall.base.lp, lp)?;
        let width = ps.get("Width").map_or(f64::NAN, P::number) * w.unit_mm;
        let height = ps.get("Height").map_or(f64::NAN, P::number) * w.unit_mm;
        let (head, reveal, lintel, through) = read_extras(w, id)?;
        let from = w.read_pset(id, "CadCraft_HostedOpening")?.and_then(|p| p.get("Source").filter(|v| v.truthy()).map(P::string));
        out.push(WallOpening {
            id,
            guid: line.a("GlobalId").val_str().unwrap_or_default(),
            wall: wall.base.id,
            wall_guid: wall.base.guid.clone(),
            storey: wall.base.storey,
            lp,
            s: OpenSpec {
                offset: host_offset(wall.base.a, wall.base.b, wall.bulge, &mx, width),
                width,
                height,
                sill: mx[14] + wall.base.base_offset,
                head,
                reveal,
                lintel,
            },
            through,
            from,
        });
    }
    Ok(out)
}

/// `notHosted(o)`: an opening repeated from the host of a hosted wall is the host's to change.
pub fn not_hosted(o: &WallOpening) -> R<()> {
    if o.from.is_some() { Err(fail("hostwall.err.derived")) } else { Ok(()) }
}

/// `checkOpening(wall, o)`
pub fn check_opening(wall: &ModelWall, o: &OpenSpec) -> R<()> {
    if !(o.width >= 50.0 && o.height >= 50.0) || !o.offset.is_finite() || !o.sill.is_finite() {
        return Err(fail("wshape.err.nofit"));
    }
    if o.offset < -0.5 || o.offset + o.width > wall.base.len + 0.5 || o.sill - wall.base.base_offset < -0.5 {
        return Err(fail("wshape.err.nofit"));
    }
    if wall.shape.is_none() && o.sill - wall.base.base_offset + o.height > wall.base.height + 0.5 {
        return Err(fail("wshape.err.nofit"));
    }
    if let Some(bad) = head_problem(o.head.as_ref(), o.width, o.height) {
        return Err(fail(bad));
    }
    if let Some(d) = o.reveal.as_ref().and_then(|r| r.depth)
        && !(d > 0.0 && d <= wall.base.t + 0.5)
    {
        return Err(fail("wshape.err.revealdepth"));
    }
    if let Some(l) = &o.lintel {
        if clean_head(o.head.as_ref()).is_some_and(|h| h.kind == "circle") {
            return Err(fail("wshape.err.lintelcircle"));
        }
        if (wall.bulge != 0.0 && !wall.bulge.is_nan()) || read_shape(wall).slant.is_some() {
            return Err(fail("wshape.err.lintelwall"));
        }
        if !(l.height >= 20.0) || !(l.bearing >= 0.0) {
            return Err(fail("wshape.err.lintelsize"));
        }
        if o.offset - l.bearing < -0.5 || o.offset + o.width + l.bearing > wall.base.len + 0.5 {
            return Err(fail("wshape.err.lintelends"));
        }
        if wall.shape.is_none() && o.sill - wall.base.base_offset + o.height + l.height > wall.base.height + 0.5 {
            return Err(fail("wshape.err.lintelhigh"));
        }
    }
    Ok(())
}

/// `writeLintel(w, id, wall, o, had)`: the lintel, an IfcBeam over the head, placed on the opening so it moves with it, a millimetre
/// proud of each face → its GlobalId ('' = none).
fn write_lintel(w: &mut W<'_>, id: Id, wall: &ModelWall, o: &OpenSpec, had: &str) -> R<String> {
    let mut beam = if had.is_empty() { None } else { w.product_by_guid(had)? };
    let Some(l) = &o.lintel else {
        if let Some(b) = beam {
            w.drop_product(&[b])?;
        }
        return Ok(String::new());
    };
    let mut guid = had.to_string();
    let name = t0("wshape.lintel");
    let material = if l.material.is_empty() { name.clone() } else { l.material.clone() };
    let beam_id = match beam.take() {
        None => {
            guid = w.guid().val_str().unwrap_or_default();
            let line = w.must(id)?;
            let olp = line.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: ObjectPlacement".into()))?;
            let lp = w.place_at(Some(olp), 0.0, 0.0, 0.0, 0.0)?;
            let oh = w.owner_history();
            let mut args = vec![w.gid_jv(&guid), oh, w.l(&name), JV::Null, w.l(&material), JV::H(lp), JV::Null, JV::Null];
            if w.v4 {
                args.push(JV::s("LINTEL"));
            }
            let b = w.make("IFCBEAM", args)?;
            w.note_guid(&guid, b);
            let st = wall.base.storey.ok_or_else(|| JsErr("TypeError: storey".into()))?;
            w.contain(b, st)?;
            b
        }
        Some(b) => {
            let mut line = w.touch(b)?;
            line.set("ObjectType", w.l(&material));
            w.write(&mut line)?;
            b
        }
    };
    let d = half_through(wall) + 1.0;
    let item = w.boxx(-l.bearing, -d, o.height, o.width + l.bearing, d, o.height + l.height)?;
    let style = w.surface_style(&name, [0.55, 0.56, 0.58], 0.0)?;
    w.style_item(item, style)?;
    let rep = w.rep("body", "Body", "SweptSolid", &[item])?;
    w.set_shape(beam_id, &[rep])?;
    let len = |v: f64| round6(w.u(v));
    let rows = [
        row("Length", "IFCPOSITIVELENGTHMEASURE", P::Num(len(o.width + 2.0 * l.bearing))),
        row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(len(l.height))),
        row("Material", "IFCLABEL", P::s(&l.material)),
    ];
    w.upsert_pset(beam_id, LINTEL_PSET, &rows)?;
    Ok(guid)
}

/// `writeExtras(w, id, wall, o)`: replace the opening's CadCraft_OpeningShape (gone when it has no head, reveal or lintel) and make its
/// lintel match.
fn write_extras(w: &mut W<'_>, id: Id, wall: &ModelWall, o: &OpenSpec) -> R<()> {
    let had = w.read_pset(id, SHAPE_PSET)?.and_then(|p| p.get("Lintel").filter(|v| v.truthy()).map(P::string)).unwrap_or_default();
    let head = clean_head(o.head.as_ref());
    let guid = write_lintel(w, id, wall, o, &had)?;
    drop_own_pset(w, id, SHAPE_PSET)?;
    let has_reveal = o.reveal.as_ref().is_some_and(|r| !r.finish.is_empty());
    if head.is_none() && !has_reveal && o.lintel.is_none() {
        return Ok(());
    }
    let len = |v: f64| P::Num(round6(w.u(v)));
    let mut rows = vec![
        row("Head", "IFCLABEL", P::s(head.as_ref().map_or("flat", |h| h.kind.as_str()))),
        row("Through", "IFCPOSITIVELENGTHMEASURE", len(wall.base.t)),
    ];
    if let Some(h) = &head {
        if h.kind == "arch" {
            rows.push(row("Rise", "IFCPOSITIVELENGTHMEASURE", len(h.rise)));
        }
        if h.kind == "rounded" {
            rows.push(row("Radius", "IFCPOSITIVELENGTHMEASURE", len(h.radius)));
        }
    }
    if let Some(r) = o.reveal.as_ref().filter(|r| !r.finish.is_empty()) {
        rows.push(row("RevealFinish", "IFCLABEL", P::s(&r.finish)));
        if let Some(d) = r.depth.filter(|d| *d > 0.0) {
            rows.push(row("RevealDepth", "IFCPOSITIVELENGTHMEASURE", len(d)));
        }
    }
    if let Some(l) = &o.lintel {
        rows.push(row("LintelHeight", "IFCPOSITIVELENGTHMEASURE", len(l.height)));
        rows.push(row("LintelBearing", "IFCLENGTHMEASURE", len(l.bearing)));
        rows.push(row("LintelMaterial", "IFCLABEL", P::s(&l.material)));
        rows.push(row("Lintel", "IFCIDENTIFIER", P::s(&guid)));
    }
    w.upsert_pset(id, SHAPE_PSET, &rows)?;
    Ok(())
}

/// `writeOpeningBody(w, id, wall, o)`: the box (or the shaped head) through the whole wall, its sizes and its extras.
pub fn write_opening_body(w: &mut W<'_>, id: Id, wall: &ModelWall, o: &OpenSpec) -> R<()> {
    // through the whole wall: a slanted wall's faces move off by tan(slant) x height, so the box reaches that far too
    let lean = match read_shape(wall).slant {
        Some(sl) => {
            sl.iter().fold(f64::NEG_INFINITY, |a, v| m::max(a, m::tan(v * std::f64::consts::PI / 180.0).abs()))
                * (o.sill - wall.base.base_offset + o.height)
        }
        None => 0.0,
    };
    let d = half_through(wall) + PROUD + lean;
    let head = clean_head(o.head.as_ref());
    let item: Id = if let Some(h) = &head {
        let k = arc_of(wall.base.a, wall.base.b, wall.bulge);
        let deep = d + k.map_or(0.0, |k| k.r - m::max(0.0, k.r * k.r - o.width * o.width / 4.0).sqrt());
        head_body(w, Some(&raw_of(h)), o.width, o.height, deep)?
    } else if let Some(cut) = opening_cut(wall.base.a, wall.base.b, wall.bulge, wall.base.t, o.offset, o.width, PROUD + lean) {
        let p = w.profile(&cut, None)?;
        w.extrude(p, 0.0, o.height)?
    } else {
        w.boxx(0.0, -d, 0.0, o.width, d, o.height)?
    };
    let rep = w.rep("body", "Body", "SweptSolid", &[item])?;
    w.set_shape(id, &[rep])?;
    let rows = [
        row("Width", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(o.width)))),
        row("Height", "IFCPOSITIVELENGTHMEASURE", P::Num(round6(w.u(o.height)))),
        row("Kind", "IFCIDENTIFIER", P::s(WALL_OPENING)),
    ];
    w.upsert_pset(id, OPENING_PSET, &rows)?;
    write_extras(w, id, wall, o)
}

/// `followThickness(w, wall, host)`: after a wall's thickness changed, the shaped cuts and lintels of its openings are made again for it.
pub fn follow_thickness(w: &mut W<'_>, wall: &ModelWall, host: &crate::draw::writer::HostIndex) -> R<()> {
    let mut mine: Vec<Id> = Vec::new();
    for id in host.voids.get(&cc_io_ifc::model::id_key(wall.base.id)).cloned().unwrap_or_default() {
        let through = w.read_pset(id, SHAPE_PSET)?.and_then(|p| p.get("Through").map(P::number));
        if let Some(t) = through
            && (t * w.unit_mm - wall.base.t).abs() > 0.5
        {
            mine.push(id);
        }
    }
    if mine.is_empty() {
        return Ok(());
    }
    for o in read_wall_openings(w, std::slice::from_ref(wall))? {
        if mine.contains(&o.id) {
            write_opening_body(w, o.id, wall, &o.s)?;
        }
    }
    Ok(())
}

/// `putOpening(w, wall, o, g)`: one wall opening written into a wall (checked first) → its id. The caller brings the wall up to date.
pub fn put_opening(w: &mut W<'_>, wall: &ModelWall, o: &OpenSpec, g: &str) -> R<Id> {
    let mut o = o.clone();
    if let Some(l) = o.lintel.as_mut() {
        l.guid = String::new(); // MW.266: a new opening makes its own lintel
    }
    check_opening(wall, &o)?;
    let (hx, hy, ang) = host_frame(&taper_row(wall), wall.bulge, o.offset, o.width);
    let lp = w.place_at(Some(wall.base.lp), hx, hy, o.sill - wall.base.base_offset, ang)?;
    let oh = w.owner_history();
    let mut args = vec![w.gid_jv(g), oh, w.l(&t0("wshape.opening")), JV::Null, JV::Null, JV::H(lp), JV::Null, JV::Null];
    if w.v4 {
        args.push(JV::s("OPENING"));
    }
    let id = w.make("IFCOPENINGELEMENT", args)?;
    w.note_guid(g, id);
    let gg = w.guid();
    let oh = w.owner_history();
    w.make("IFCRELVOIDSELEMENT", vec![gg, oh, JV::Null, JV::Null, JV::H(wall.base.id), JV::H(id)])?;
    write_opening_body(w, id, wall, &o)?;
    Ok(id)
}

/// What an op that makes things returns: `{ id, ids, made }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpOut {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub made: Vec<(String, Id)>,
}

fn wall_by_guid(w: &mut W<'_>, guid: &str) -> R<Option<ModelWall>> {
    Ok(read_model_walls(w, None)?.into_iter().find(|x| x.base.guid == guid))
}

/// `addWallOpening(spec)`'s body. `spec.sill` NaN = the wall's base.
pub fn add_wall_opening_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, wall_guid: &str, spec: &OpenSpec) -> R<OpOut> {
    let wall = wall_by_guid(w, wall_guid)?.ok_or_else(|| fail("model.err.nowall"))?;
    let mut o = spec.clone();
    o.sill = if spec.sill.is_finite() { spec.sill } else { wall.base.base_offset };
    let g = w.guid().val_str().unwrap_or_default();
    let id = put_opening(w, &wall, &o, &g)?;
    regen_walls(w, wall.base.storey, Some(std::slice::from_ref(&wall.base.guid)), &mut ctx.wall)?;
    Ok(OpOut { id: Some(id), ids: vec![id], made: vec![(g, id)] })
}
/// `addWallOpening(spec)`
pub fn add_wall_opening(w: &mut W<'_>, ctx: &mut Ctx<'_>, wall_guid: &str, spec: &OpenSpec) -> R<OpOut> {
    op(w, ctx, |w, ctx| add_wall_opening_inner(w, ctx, wall_guid, spec))
}

/// The changes `changeWallOpening` takes (a number given only when finite; `head`, `reveal`, `lintel` given when the key is there).
#[derive(Clone, Debug, Default)]
pub struct OpeningChange {
    pub offset: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub sill: Option<f64>,
    pub head: Option<Option<RawHead>>,
    /// `c.head.dia` (a circle's diameter)
    pub head_dia: Option<f64>,
    pub reveal: Option<Option<Reveal>>,
    pub lintel: Option<Option<Lintel>>,
}

/// `changeWallOpening(guid, ch)`'s body.
pub fn change_wall_opening_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, c: &OpeningChange) -> R<OpOut> {
    let walls = read_model_walls(w, None)?;
    let o0 = read_wall_openings(w, &walls)?.into_iter().find(|x| x.guid == guid).ok_or_else(|| fail("wshape.err.nofit"))?;
    not_hosted(&o0)?;
    let wall = walls.iter().find(|x| x.base.guid == o0.wall_guid).ok_or_else(|| JsErr("TypeError: wall".into()))?;
    let mut o = o0.s.clone();
    let fin = |v: &Option<f64>| v.filter(|x| x.is_finite());
    if let Some(v) = fin(&c.offset) {
        o.offset = v;
    }
    if let Some(v) = fin(&c.width) {
        o.width = v;
    }
    if let Some(v) = fin(&c.height) {
        o.height = v;
    }
    if let Some(v) = fin(&c.sill) {
        o.sill = v;
    }
    if let Some(h) = &c.head {
        o.head = h.clone();
    }
    if let Some(r) = &c.reveal {
        o.reveal = r.clone();
    }
    if let Some(l) = &c.lintel {
        o.lintel = l.clone();
    }
    if clean_head(o.head.as_ref()).is_some_and(|h| h.kind == "circle") {
        // a circle has one size, its diameter (typed as the width or the height); it keeps its centre
        let was_circle = clean_head(o0.s.head.as_ref()).is_some_and(|h| h.kind == "circle");
        let dia = if c.head_dia.is_some_and(|d| d > 0.0) {
            c.head_dia.unwrap_or(f64::NAN)
        } else if let Some(v) = fin(&c.width) {
            v
        } else if let Some(v) = fin(&c.height) {
            v
        } else if was_circle {
            o0.s.width
        } else {
            m::min(o.width, o.height)
        };
        if fin(&c.offset).is_none() {
            o.offset = o0.s.offset + (o0.s.width - dia) / 2.0;
        }
        if fin(&c.sill).is_none() {
            o.sill = o0.s.sill + (o0.s.height - dia) / 2.0;
        }
        o.width = dia;
        o.height = dia;
        if !c.lintel.as_ref().is_some_and(Option::is_some) {
            o.lintel = None;
        }
    }
    check_opening(wall, &o)?;
    let (hx, hy, ang) = host_frame(&taper_row(wall), wall.bulge, o.offset, o.width);
    w.move_placement(o0.lp, hx, hy, o.sill - wall.base.base_offset, ang)?;
    write_opening_body(w, o0.id, wall, &o)?;
    regen_walls(w, wall.base.storey, Some(std::slice::from_ref(&wall.base.guid)), &mut ctx.wall)?;
    Ok(OpOut { id: Some(o0.id), ids: vec![o0.id], made: Vec::new() })
}
/// `changeWallOpening(guid, ch)`
pub fn change_wall_opening(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, c: &OpeningChange) -> R<OpOut> {
    op(w, ctx, |w, ctx| change_wall_opening_inner(w, ctx, guid, c))
}

fn unique_storeys<'a>(it: impl Iterator<Item = &'a Option<Id>>) -> Vec<Option<Id>> {
    let mut out: Vec<Option<Id>> = Vec::new();
    for s in it {
        if !out.contains(s) {
            out.push(*s);
        }
    }
    out
}

/// `removeWallOpenings(guids)`'s body.
pub fn remove_wall_openings_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<OpOut> {
    let walls = read_model_walls(w, None)?;
    let list: Vec<WallOpening> = read_wall_openings(w, &walls)?.into_iter().filter(|x| guids.contains(&x.guid)).collect();
    for o in &list {
        not_hosted(o)?;
    }
    if !list.is_empty() {
        let ids: Vec<Id> = list.iter().map(|x| x.id).collect();
        w.drop_product(&ids)?;
    }
    for st in unique_storeys(list.iter().map(|x| &x.storey)) {
        let g: Vec<String> = list.iter().filter(|x| x.storey == st).map(|x| x.wall_guid.clone()).collect();
        regen_walls(w, st, Some(&g), &mut ctx.wall)?;
    }
    Ok(OpOut::default())
}
/// `removeWallOpenings(guids)`
pub fn remove_wall_openings(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<OpOut> {
    op(w, ctx, |w, ctx| remove_wall_openings_inner(w, ctx, guids))
}

/// What `setWallShape` changes (`'profile' in ch` ...): each field is given or not.
#[derive(Clone, Debug, Default)]
pub struct ShapeChange {
    /// `Some(None)` = clear
    pub profile: Option<Option<Profile>>,
    pub attach_top: Option<String>,
    pub attach_base: Option<String>,
    /// `Some(None)` = clear; the list is kept only when some entry is not zero
    pub slant: Option<Option<Vec<f64>>>,
}

/// `JSON.stringify` of a profile as `setWallShape` writes it.
pub fn profile_text(p: &Profile) -> String {
    let pts = |l: &Vec<[f64; 2]>| {
        format!(
            "[{}]",
            l.iter().map(|q| format!("[{},{}]", crate::js::num_str(q[0]), crate::js::num_str(q[1]))).collect::<Vec<_>>().join(",")
        )
    };
    let mut parts = Vec::new();
    if let Some(t) = &p.top {
        parts.push(format!("\"top\":{}", pts(t)));
    }
    if let Some(b) = &p.bottom {
        parts.push(format!("\"bottom\":{}", pts(b)));
    }
    format!("{{{}}}", parts.join(","))
}
fn slant_text(s: &Option<Vec<f64>>) -> String {
    s.as_ref().map(|v| v.iter().map(|x| crate::js::num_str(*x)).collect::<Vec<_>>().join(",")).unwrap_or_default()
}

/// `applyShape(w, wall, ch)`
pub fn apply_shape(w: &mut W<'_>, wall: &ModelWall, ch: &ShapeChange, choices: &[crate::draw::wall_attach::AttachChoice]) -> R<()> {
    let cur = read_shape(wall);
    let mut next: Shape = cur.clone();
    if let Some(p) = &ch.profile {
        next.profile = p.clone().filter(|p| p.top.is_some() || p.bottom.is_some());
    }
    if let Some(a) = &ch.attach_top {
        next.attach_top = a.clone();
    }
    if let Some(a) = &ch.attach_base {
        next.attach_base = a.clone();
    }
    if let Some(s) = &ch.slant {
        next.slant = s.clone().filter(|v| v.iter().any(|x| x.abs() > 1e-9));
    }
    if next != cur {
        pin_guard_props(w, wall.base.id, &["shape"])?; // MW.315
    }
    // points the wall already has past its ends (a made-editable wall's mitred corner) may stay there
    let mut had: Vec<f64> = Vec::new();
    if let Some(p) = &cur.profile {
        for l in [&p.top, &p.bottom].into_iter().flatten() {
            had.extend(l.iter().map(|q| q[0]));
        }
    }
    let len = wall.base.len;
    let over = [m::max(0.0, -had.iter().fold(0.0, |a, v| m::min(a, *v))), m::max(0.0, had.iter().fold(len, |a, v| m::max(a, *v)) - len)];
    if let Some(p) = &next.profile {
        check_profile(p.top.as_deref(), len, over)?;
        check_profile(p.bottom.as_deref(), len, over)?;
    }
    if let Some(s) = &next.slant
        && !(s.len() <= 2 && s.iter().all(|v| v.is_finite() && v.abs() < 60.0))
    {
        return Err(fail("wshape.err.slant"));
    }
    if !next.attach_top.is_empty() && !choices.iter().any(|c| c.guid == next.attach_top && c.top) {
        return Err(fail("wshape.err.attach"));
    }
    if !next.attach_base.is_empty() && !choices.iter().any(|c| c.guid == next.attach_base && c.base) {
        return Err(fail("wshape.err.attach"));
    }
    let pr = next.profile.as_ref().map(profile_text).unwrap_or_default();
    let rows = [
        row("Profile", "IFCTEXT", P::s(&pr)),
        row("AttachTop", "IFCIDENTIFIER", P::s(&next.attach_top)),
        row("AttachBase", "IFCIDENTIFIER", P::s(&next.attach_base)),
        row("Slant", "IFCLABEL", P::s(&slant_text(&next.slant))),
        row("ShapeKey", "IFCIDENTIFIER", P::s("")),
    ];
    w.upsert_pset(wall.base.id, WALL_PSET, &rows)?;
    Ok(())
}

/// `setWallShape(guid, changes)`'s body.
pub fn set_wall_shape_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, ch: &ShapeChange) -> R<OpOut> {
    let wall = wall_by_guid(w, guid)?.ok_or_else(|| fail("model.err.nowall"))?;
    let choices = crate::draw::wall_attach::attach_choices(w)?;
    apply_shape(w, &wall, ch, &choices)?;
    regen_walls(w, wall.base.storey, Some(&[guid.to_string()]), &mut ctx.wall)?;
    Ok(OpOut { id: Some(wall.base.id), ids: vec![wall.base.id], made: Vec::new() })
}
/// `setWallShape(guid, changes)`
pub fn set_wall_shape(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, ch: &ShapeChange) -> R<OpOut> {
    op(w, ctx, |w, ctx| set_wall_shape_inner(w, ctx, guid, ch))
}
/// `setWallShapeIn(w, wall, changes)` (MW.1346): the same inside another op. The caller brings the wall up to date.
pub fn set_wall_shape_in(w: &mut W<'_>, wall: &ModelWall, ch: &ShapeChange) -> R<()> {
    let choices = crate::draw::wall_attach::attach_choices(w)?;
    apply_shape(w, wall, ch, &choices)
}
/// `setWallsShape(guids, changes)`'s body: the same change on several walls as one step.
pub fn set_walls_shape_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String], ch: &ShapeChange) -> R<OpOut> {
    let all = read_model_walls(w, None)?;
    let walls: Vec<&ModelWall> = guids.iter().filter_map(|g| all.iter().find(|x| &x.base.guid == g)).collect();
    if walls.is_empty() {
        return Err(fail("model.err.nowall"));
    }
    for wall in &walls {
        let choices = crate::draw::wall_attach::attach_choices(w)?;
        apply_shape(w, wall, ch, &choices)?;
    }
    for st in unique_storeys(walls.iter().map(|x| &x.base.storey)) {
        let g: Vec<String> = walls.iter().filter(|x| x.base.storey == st).map(|x| x.base.guid.clone()).collect();
        regen_walls(w, st, Some(&g), &mut ctx.wall)?;
    }
    Ok(OpOut { id: walls.first().map(|x| x.base.id), ids: walls.iter().map(|x| x.base.id).collect(), made: Vec::new() })
}
/// `setWallsShape(guids, changes)`
pub fn set_walls_shape(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String], ch: &ShapeChange) -> R<OpOut> {
    op(w, ctx, |w, ctx| set_walls_shape_inner(w, ctx, guids, ch))
}

// ------------------------------------------------------------------------------------------ MW.516: the base of a wall on the ground

/// `groundBottom(wall, ground, step)`: the wall's bottom line on the ground: for each `step` length the lowest finished ground along it,
/// as mm above the wall's base (negative = below), level across the step and a jump to the next. `ground(x, y)` in the wall's own plan
/// frame. None where the wall has no ground under it.
pub fn ground_bottom(wall: &ModelWall, ground: &dyn Fn(f64, f64) -> Option<f64>, step: f64) -> Option<Vec<[f64; 2]>> {
    let (a, b) = (wall.base.a, wall.base.b);
    let l = wall.base.len;
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let n = m::max(1.0, (l / step - 1e-9).ceil()) as usize;
    let mut zs: Vec<Option<f64>> = Vec::new();
    for i in 0..n {
        let s0 = i as f64 * step;
        let s1 = m::min(l, (i as f64 + 1.0) * step);
        let k = m::max(2.0, ((s1 - s0) / 50.0).ceil()) as usize;
        let mut lo = f64::INFINITY;
        for j in 0..=k {
            let s = s0 + (s1 - s0) * j as f64 / k as f64;
            if let Some(g) = ground(a[0] + u[0] * s, a[1] + u[1] * s)
                && g < lo
            {
                lo = g;
            }
        }
        zs.push(if lo.is_finite() { Some(m::round((lo - wall.base.base_offset) * 10.0) / 10.0) } else { None });
    }
    if zs.iter().all(Option::is_none) {
        return None;
    }
    let mut last = zs.iter().find_map(|z| *z);
    for z in zs.iter_mut() {
        if z.is_none() {
            *z = last;
        } else {
            last = *z;
        }
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    for i in 0..n {
        let zi = zs.get(i).copied().flatten().unwrap_or(f64::NAN);
        let ia = i as f64;
        let a0 = if i > 0 { m::min(l, ia * step + 0.5) } else { 0.0 };
        let b0 = m::min(l, (ia + 1.0) * step);
        if let Some(lastp) = out.last_mut()
            && lastp[1] == zi
        {
            *lastp = [b0, zi];
            continue;
        }
        if a0 >= b0 {
            continue;
        }
        out.push([a0, zi]);
        out.push([b0, zi]);
    }
    for i in 1..out.len() {
        if out[i][0] <= out[i - 1][0] {
            out[i][0] = out[i - 1][0] + 0.25;
        }
    }
    if out.len() >= 2 { Some(out) } else { None }
}

/// `ground(x, y)` for the storey's plan frame: the finished grade in the storey's heights (None outside the ground or without ground).
pub fn ground_lookup(w: &mut W<'_>, storey: Option<Id>) -> R<Option<Box<dyn Fn(f64, f64) -> Option<f64>>>> {
    let Some(g) = crate::draw::resterrain::ground(w)? else { return Ok(None) };
    let mx = match storey {
        Some(s) => Some(w.storey_world(s)?),
        None => None,
    };
    Ok(Some(Box::new(move |x: f64, y: f64| {
        let q = match &mx {
            Some(mm) => [mm[0] * x + mm[4] * y + mm[12], mm[1] * x + mm[5] * y + mm[13]],
            None => [x, y],
        };
        let dz = mx.as_ref().map_or(0.0, |mm| mm[14]);
        let z = crate::draw::resterrain::ground_at(Some(&g), q[0], q[1])?;
        if z.is_finite() { Some(z - dz) } else { None }
    })))
}

/// `applyOnGround(w, wall, step, ground)`: sets the wall's bottom line from the ground (inside a writer) → whether the shape was written.
fn apply_on_ground(w: &mut W<'_>, wall: &ModelWall, step: f64, ground: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> R<bool> {
    let cur = read_shape(wall);
    let line = ground.and_then(|g| ground_bottom(wall, g, step));
    let Some(line) = line else { return Ok(false) };
    let top = cur.profile.as_ref().and_then(|p| p.top.clone());
    check_profile(Some(&line), wall.base.len, [0.0, 0.0])?;
    let text = profile_text(&Profile { top, bottom: Some(line) });
    w.upsert_pset(wall.base.id, WALL_PSET, &[row("Profile", "IFCTEXT", P::s(&text)), row("ShapeKey", "IFCIDENTIFIER", P::s(""))])?;
    Ok(true)
}

/// `readBaseOnGround(w, wall)` → (on the ground, step mm)
pub fn read_base_on_ground(w: &mut W<'_>, wall: &ModelWall) -> R<(bool, f64)> {
    let ps = w.read_pset(wall.base.id, WALL_PSET)?.unwrap_or_default();
    let on = match ps.get("GroundBase") {
        Some(P::Bool(true)) => true,
        Some(p @ P::Str(_)) => p.string() == "true",
        _ => false,
    };
    let st = ps.get("GroundStep").map_or(f64::NAN, P::number) * w.unit_mm;
    Ok((on, if st > 0.0 { st } else { GROUND_STEP }))
}

/// `setWallBaseOnGround(guid, { onGround, step })`'s body.
pub fn set_wall_base_on_ground_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, on_ground: bool, step: f64) -> R<OpOut> {
    let wall = wall_by_guid(w, guid)?.ok_or_else(|| fail("model.err.nowall"))?;
    if wall.bulge != 0.0 && !wall.bulge.is_nan() {
        return Err(fail("wshape.err.curved"));
    }
    if !(step >= 20.0 && step <= 5000.0) {
        return Err(fail("wshape.err.step"));
    }
    pin_guard_props(w, wall.base.id, &["shape"])?;
    if on_ground {
        let g = ground_lookup(w, wall.base.storey)?;
        if !apply_on_ground(w, &wall, step, g.as_deref())? {
            return Err(fail("wshape.err.noground"));
        }
    }
    w.upsert_pset(
        wall.base.id,
        WALL_PSET,
        &[row("GroundBase", "IFCBOOLEAN", P::Bool(on_ground)), row("GroundStep", "IFCLENGTHMEASURE", P::Num(round6(w.u(step))))],
    )?;
    regen_walls(w, wall.base.storey, Some(&[guid.to_string()]), &mut ctx.wall)?;
    Ok(OpOut { id: Some(wall.base.id), ids: vec![wall.base.id], made: Vec::new() })
}
/// `setWallBaseOnGround(guid, ...)`
pub fn set_wall_base_on_ground(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, on_ground: bool, step: f64) -> R<OpOut> {
    op(w, ctx, |w, ctx| set_wall_base_on_ground_inner(w, ctx, guid, on_ground, step))
}

/// `rebuildWallBasesOnGround(w)`: after the ground or a pad changed, walls flagged GroundBase get their bottom line again → how many.
pub fn rebuild_wall_bases_on_ground(w: &mut W<'_>, ctx: &mut Ctx<'_>) -> R<usize> {
    let Ok(walls) = read_model_walls(w, None) else { return Ok(0) };
    let mut by: Vec<(Option<Id>, Vec<String>)> = Vec::new();
    let mut n = 0;
    for wall in &walls {
        if wall.bulge != 0.0 && !wall.bulge.is_nan() {
            continue;
        }
        let (on, step) = read_base_on_ground(w, wall)?;
        if !on {
            continue;
        }
        let Some(g) = ground_lookup(w, wall.base.storey)? else { continue };
        if !apply_on_ground(w, wall, step, Some(g.as_ref()))? {
            continue;
        }
        match by.iter_mut().find(|(s, _)| *s == wall.base.storey) {
            Some((_, l)) => l.push(wall.base.guid.clone()),
            None => by.push((wall.base.storey, vec![wall.base.guid.clone()])),
        }
        n += 1;
    }
    for (st, list) in by {
        regen_walls(w, st, Some(&list), &mut ctx.wall)?;
    }
    Ok(n)
}

// --------------------------------------------------------------------------------------- copies carry the shape (walls-shape-10)

/// What `copyShape` takes of the source wall (a row read BEFORE the copy was made, or of another level).
pub struct CopySource<'a> {
    pub wall: &'a ModelWall,
    /// `readWallOpenings` rows of the source (all walls; `copyShape` takes the ones of this wall)
    pub openings: &'a [WallOpening],
}

/// `copyShape(w, src, dstGuid, { guidFor, attach, openings })`: the shape settings and wall openings of `src` written onto the wall `dst_guid`
/// → true when anything was written (the caller brings the walls up to date: regenWalls with the copy forced). `attach(guid)` names what
/// the copy attaches to for a source target ('' = no copy: the link is dropped).
pub fn copy_shape(
    w: &mut W<'_>,
    src: &CopySource<'_>,
    dst_guid: &str,
    guid_for: &mut dyn FnMut(&mut W<'_>, &str) -> String,
    attach: &dyn Fn(&str) -> String,
) -> R<bool> {
    let Some(dst) = wall_by_guid(w, dst_guid)? else { return Ok(false) };
    let mut wrote = false;
    if src.wall.shape.is_some() {
        let sh = read_shape(src.wall);
        let at = if sh.attach_top.is_empty() { String::new() } else { attach(&sh.attach_top) };
        let ab = if sh.attach_base.is_empty() { String::new() } else { attach(&sh.attach_base) };
        let pr = sh.profile.as_ref().map(profile_text).unwrap_or_default();
        if !pr.is_empty() || !at.is_empty() || !ab.is_empty() || sh.slant.is_some() {
            let st = slant_text(&sh.slant);
            let rows = [
                row("Profile", "IFCTEXT", P::s(&pr)),
                row("AttachTop", "IFCIDENTIFIER", P::s(&at)),
                row("AttachBase", "IFCIDENTIFIER", P::s(&ab)),
                row("Slant", "IFCLABEL", P::s(&st)),
                row("ShapeKey", "IFCIDENTIFIER", P::s("")),
            ];
            w.upsert_pset(dst.base.id, WALL_PSET, &rows)?;
            wrote = true;
        }
    }
    // the copy as the writers now read it
    let dst = wall_by_guid(w, dst_guid)?.unwrap_or(dst);
    for o in src.openings.iter().filter(|x| x.wall_guid == src.wall.base.guid) {
        if o.from.is_some() && dst.host_tie.is_some() {
            continue; // MW.1653: the hosted copy takes these from its own host
        }
        let spec = OpenSpec { sill: o.s.sill - src.wall.base.base_offset + dst.base.base_offset, ..o.s.clone() };
        let g = guid_for(w, &o.guid);
        match put_opening(w, &dst, &spec, &g) {
            Ok(_) => wrote = true,
            Err(e) => {
                if !is_key_err(&e) {
                    return Err(e);
                }
            }
        }
    }
    Ok(wrote)
}

/// A JsErr that carries a lang key (`e.key`): the writers' `fail(key)` errors are `key_err` ones whose message is a catalog key (one word
/// with dots); a TypeError of the engine has spaces.
pub fn is_key_err(e: &JsErr) -> bool {
    !e.0.contains(' ') && e.0.contains('.')
}

// ----------------------------------------------------------------------------------------------------- the Shape hook afterMove

/// The Shape hooks' `afterMove(w, before, after, guids)`: wall openings keep their place in the world when their wall's start slides along
/// its line (as doors do); one that no longer fits refuses the change.
pub fn after_move(w: &mut W<'_>, before: &[ModelWall], after: &[ModelWall], guids: &[String]) -> R<()> {
    let mine: Vec<WallOpening> = read_wall_openings(w, after)?.into_iter().filter(|o| guids.contains(&o.wall_guid)).collect();
    for o in mine {
        let (Some(a), Some(b)) = (before.iter().find(|x| x.base.guid == o.wall_guid), after.iter().find(|x| x.base.guid == o.wall_guid))
        else {
            continue;
        };
        let truthy = |v: f64| v != 0.0 && !v.is_nan();
        if truthy(a.bulge) || truthy(b.bulge) {
            // a curved wall: the opening keeps its distance along the arc and is set square to it again
            if o.from.is_none() && (o.s.offset < -0.5 || o.s.offset + o.s.width > b.base.len + 0.5) {
                return Err(fail("model.err.nofit"));
            }
            let (hx, hy, ang) = host_frame(&taper_row(b), b.bulge, o.s.offset, o.s.width);
            w.move_placement(o.lp, hx, hy, o.s.sill - b.base.base_offset, ang)?;
            write_opening_body(w, o.id, b, &o.s)?;
            continue;
        }
        let ua: V2 = [(a.base.b[0] - a.base.a[0]) / a.base.len, (a.base.b[1] - a.base.a[1]) / a.base.len];
        let ub: V2 = [(b.base.b[0] - b.base.a[0]) / b.base.len, (b.base.b[1] - b.base.a[1]) / b.base.len];
        let same = (ua[0] * ub[1] - ua[1] * ub[0]).abs() < 1e-9 && ua[0] * ub[0] + ua[1] * ub[1] > 0.0;
        let shift = if same { (b.base.a[0] - a.base.a[0]) * ua[0] + (b.base.a[1] - a.base.a[1]) * ua[1] } else { 0.0 };
        let off = o.s.offset - shift;
        if shift.abs() > 1e-6 {
            w.move_placement(o.lp, off, 0.0, o.s.sill - b.base.base_offset, 0.0)?;
        }
        if o.from.is_none() && (off < -0.5 || off + o.s.width > b.base.len + 0.5) {
            return Err(fail("model.err.nofit")); // MW.1653: a repeated opening is clipped again by wall-host.js
        }
    }
    Ok(())
}
