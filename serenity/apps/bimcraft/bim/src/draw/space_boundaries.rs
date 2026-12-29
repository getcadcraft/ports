//! space-boundaries.js (BimCraft 0.17.0) — a room's height under its ceiling and its IfcRelSpaceBoundary lines (0.12, #1987).
//!
//!   `space_height(lv, loop, L, ceilings)` → height `h`, the level's `full` height and the lowest ceiling that is lower
//!   `write_boundaries(w, space, loop, ...)` → how many were written (the space's boundaries now are dropped first): one
//!     IfcRelSpaceBoundary (Name "1stLevel", PHYSICAL) per run of the room's outline along one wall (INTERNAL, or EXTERNAL when the wall
//!     is on the building's outline), then the room's own floor and its ceiling (an IfcCurveBoundedPlane at 0 and at h, NOTDEFINED)
//!   `boundary_index(w)` → space → its IfcRelSpaceBoundary ids
//!
//! `L` is [`StoreyLoops`] (walls, wall outlines, rooms and outlines of a level).

use std::collections::HashMap;

use cc_io_ifc::model::{Id, id_key};

use crate::api::R;
use crate::draw::m::V2;
use crate::draw::rooms::{Outline, Room, in_poly, label_point, loop_at};
use crate::draw::slabs::{Ceiling, Floor, Lv, StoreyLoops};
use crate::draw::writer::{W, round6};
use crate::wapi::JV;

const TOL: f64 = 1.0; // mm: a room edge lies on a wall face

fn on_seg(p: V2, a: V2, b: V2) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let u = if l2 != 0.0 { f64::max(0.0, f64::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    f64::hypot(a[0] + u * dx - p[0], a[1] + u * dy - p[1]) <= TOL
}
/// `onRing(p, ring)`: the point lies on an edge of the ring (within 1 mm)
pub fn on_ring(p: V2, ring: &[V2]) -> bool {
    let n = ring.len();
    ring.iter().enumerate().any(|(i, &a)| on_seg(p, a, ring.get((i + 1) % n.max(1)).copied().unwrap_or(a)))
}
fn mid(a: V2, b: V2) -> V2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

/// `inOutline(L, o, loop)`: is the room inside building outline `o` (of the same level)?
pub fn in_outline(o: Option<&Outline>, lp: &Room) -> bool {
    let p = label_point(&lp.poly);
    o.is_some_and(|o| in_poly(p[0], p[1], &o.poly))
}

/// What a floor or ceiling covers: `mode` room / building / outline (its own `points`), its `seed`.
fn covers(l: &StoreyLoops, mode: &str, seed: V2, points: Option<&[V2]>, lp: &Room) -> bool {
    match mode {
        "outline" => {
            let Some(pts) = points.filter(|p| p.len() >= 3) else { return false };
            let p = label_point(&lp.poly);
            in_poly(p[0], p[1], pts)
        }
        "building" => in_outline(loop_at(&l.loops.outlines, seed), lp),
        _ => loop_at(&l.loops.rooms, seed).is_some_and(|r| std::ptr::eq(r, lp)),
    }
}

/// What `spaceHeight` answers.
#[derive(Clone, Debug)]
pub struct SpaceHeight {
    pub h: f64,
    pub full: f64,
    /// the lowest ceiling drawn in that room when it is lower than the level (its index in the list given)
    pub ceiling: Option<usize>,
}

/// `spaceHeight(lv, loop, L, ceilings)`
pub fn space_height(lv: &Lv, lp: &Room, l: &StoreyLoops, ceilings: &[&Ceiling]) -> SpaceHeight {
    let full = match &lv.above {
        Some(a) => a.elevation - lv.level.elevation,
        None => lv.level.height,
    };
    let mut best: Option<usize> = None;
    for (i, c) in ceilings.iter().enumerate() {
        let lower = best.and_then(|b| ceilings.get(b)).is_none_or(|b| c.height < b.height);
        if c.height > 0.0 && c.height < full && covers(l, &c.mode, c.seed, c.points.as_deref(), lp) && lower {
            best = Some(i);
        }
    }
    SpaceHeight { h: best.and_then(|b| ceilings.get(b)).map_or(full, |c| c.height), full, ceiling: best }
}

/// `floorOf(L, loop, floors)`: the room's own floor slab among the level's floors, or none (its index).
pub fn floor_of(l: &StoreyLoops, lp: &Room, floors: &[&Floor]) -> Option<usize> {
    floors.iter().position(|f| covers(l, &f.mode, f.seed, None, lp))
}

/// `boundaryIndex(w)`: space → its IfcRelSpaceBoundary ids
pub fn boundary_index(w: &W<'_>) -> R<HashMap<u64, Vec<Id>>> {
    let mut m: HashMap<u64, Vec<Id>> = HashMap::new();
    for rid in w.api.ids("IFCRELSPACEBOUNDARY", true) {
        let l = w.must(rid)?;
        if let Some(s) = l.a("RelatingSpace").href() {
            m.entry(id_key(s)).or_default().push(rid);
        }
    }
    Ok(m)
}

/// `dropBoundaries(w, rels)`
pub fn drop_boundaries(w: &mut W<'_>, rels: &[Id]) -> R<()> {
    for &rid in rels {
        let Some(l) = w.line(rid)? else { continue };
        let cg = l.a("ConnectionGeometry").href();
        w.touch_only(rid)?;
        w.api.delete(rid);
        if let Some(cg) = cg {
            w.drop_tree(cg)?;
        }
    }
    Ok(())
}

/// What `writeBoundaries` is given besides the room.
pub struct BoundaryCtx<'a> {
    pub l: &'a StoreyLoops,
    pub h: f64,
    pub floor: Option<Id>,
    pub ceiling: Option<Id>,
    pub old: &'a [Id],
}

fn rel(w: &mut W<'_>, space: Id, el: Id, surf: Id, io: &str) -> R<Id> {
    let g = w.guid();
    let oh = w.owner_history();
    let name = w.l("1stLevel");
    let cg = w.make("IFCCONNECTIONSURFACEGEOMETRY", vec![JV::H(surf), JV::Null])?;
    w.make("IFCRELSPACEBOUNDARY", vec![g, oh, name, JV::Null, JV::H(space), JV::H(el), JV::H(cg), JV::s("PHYSICAL"), JV::s(io)])
}

/// `writeBoundaries(w, spaceId, loop, { L, h, floor, ceiling, old })` → how many written
pub fn write_boundaries(w: &mut W<'_>, space: Id, lp: &Room, c: &BoundaryCtx<'_>) -> R<usize> {
    drop_boundaries(w, c.old)?;
    if !(c.h > 0.0) {
        return Ok(0);
    }
    let id_of: HashMap<&str, Id> = c.l.walls.iter().map(|x| (x.guid.as_str(), x.id)).collect();
    let polys = &c.l.wall_polys;
    let mut ext: HashMap<String, bool> = HashMap::new();
    let mut is_ext = |g: &str, poly: &[V2]| -> bool {
        *ext.entry(g.to_string()).or_insert_with(|| {
            !poly.is_empty()
                && c.l.loops.outlines.iter().any(|o| {
                    let n = o.poly.len();
                    o.poly.iter().enumerate().any(|(i, &a)| on_ring(mid(a, o.poly.get((i + 1) % n.max(1)).copied().unwrap_or(a)), poly))
                })
        })
    };
    let wall_at = |a: V2, b: V2| -> Option<&String> {
        let p = mid(a, b);
        polys.iter().find(|(g, poly)| id_of.contains_key(g.as_str()) && on_ring(p, poly)).map(|(g, _)| g)
    };
    let mut n = 0usize;
    let rings: Vec<&Vec<V2>> = std::iter::once(&lp.poly).chain(lp.holes.iter()).collect();
    for ring in rings {
        let nn = ring.len();
        if nn < 3 {
            continue;
        }
        let at = |i: usize| ring.get(i % nn).copied().unwrap_or([0.0; 2]);
        let tags: Vec<Option<&String>> = (0..nn).map(|i| wall_at(at(i), at(i + 1))).collect();
        let tag = |i: usize| tags.get(i % nn).copied().flatten();
        let mut start = (0..nn).find(|&i| tag(i) != tag((i + nn - 1) % nn)).unwrap_or(0);
        if start >= nn {
            start = 0;
        }
        let mut k = 0usize;
        while k < nn {
            let i = (start + k) % nn;
            let g = tag(i);
            let mut len = 1usize;
            while k + len < nn && tag(start + k + len) == g {
                len += 1;
            }
            if let Some(g) = g {
                let pts: Vec<V2> = (0..=len).map(|j| at(i + j)).collect();
                let pl = w.polyline2(&pts, false)?;
                let prof = w.make("IFCARBITRARYOPENPROFILEDEF", vec![JV::s("CURVE"), JV::Null, JV::H(pl)])?;
                let ax = w.axis3(0.0, 0.0, 0.0, 0.0)?;
                let dr = w.dir3(0.0, 0.0, 1.0)?;
                let depth = round6(w.u(c.h));
                let surf = w.make("IFCSURFACEOFLINEAREXTRUSION", vec![JV::H(prof), JV::H(ax), JV::H(dr), JV::Num(depth)])?;
                let poly = polys.iter().find(|(x, _)| x == g).map(|(_, p)| p.as_slice()).unwrap_or(&[]);
                let io = if is_ext(g, poly) { "EXTERNAL" } else { "INTERNAL" };
                if let Some(&el) = id_of.get(g.as_str()) {
                    rel(w, space, el, surf, io)?;
                }
                n += 1;
            }
            k += len;
        }
    }
    let mut flat = |w: &mut W<'_>, z: f64| -> R<Id> {
        let ax = w.axis3(0.0, 0.0, z, 0.0)?;
        let pl = w.make("IFCPLANE", vec![JV::H(ax)])?;
        let outer = w.polyline2(&lp.poly, true)?;
        let mut hs = Vec::new();
        for h in &lp.holes {
            hs.push(JV::H(w.polyline2(h, true)?));
        }
        w.make("IFCCURVEBOUNDEDPLANE", vec![JV::H(pl), JV::H(outer), JV::L(hs)])
    };
    if let Some(f) = c.floor
        && w.line(f)?.is_some()
    {
        let s = flat(w, 0.0)?;
        rel(w, space, f, s, "NOTDEFINED")?;
        n += 1;
    }
    if let Some(ce) = c.ceiling
        && w.line(ce)?.is_some()
    {
        let s = flat(w, c.h)?;
        rel(w, space, ce, s, "NOTDEFINED")?;
        n += 1;
    }
    Ok(n)
}

/// `readBoundaries(w, spaceId)` (for tests): a boundary's element GlobalId and its INTERNAL / EXTERNAL.
pub fn read_boundaries(w: &W<'_>, space: Id) -> R<Vec<(Id, String, String)>> {
    let idx = boundary_index(w)?;
    let mut out = Vec::new();
    for &rid in idx.get(&id_key(space)).map(Vec::as_slice).unwrap_or(&[]) {
        let l = w.must(rid)?;
        let guid = match l.a("RelatedBuildingElement").href() {
            Some(e) => w.line(e)?.map(|x| x.a("GlobalId").val_str().unwrap_or_default()).unwrap_or_default(),
            None => String::new(),
        };
        out.push((rid, guid, l.a("InternalOrExternalBoundary").val_str().unwrap_or_default()));
    }
    Ok(out)
}
