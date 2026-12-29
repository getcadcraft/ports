//! model-ops.js (BimCraft 0.17.0), the wall part: `op`'s frame, `settle`, `afterOpenings`, `regenAll`, `afterWallMove`,
//! `rejoinAssemblyCorners`, `saveWallAssembly`, `drawWalls`, `changeWall`, `changeWalls`.
//!
//! The JavaScript `op` ends every change by calling about twenty follow-ups that live in other modules (finish coverings, plan
//! annotations, spaces, beam cuts, numbering, ...). Those are not ported (their modules belong to other slices, or need the manifold
//! mesh engine): they are the steps of [`Follow`], handed to the host ([`OpHost::follow`], default nothing), in the JavaScript's order.
//! The doors and windows the wall changes carry along are read and moved through the host too ([`OpHost::read_openings`],
//! [`OpHost::set_opening_offset`]); the default is the Rust `openings.rs`, which is the 0.5 reader and writer (the 0.17 one,
//! `model-openings.js`, is not in the Rust tree). The Shape hooks' `afterMove` is [`OpHost::shape_after_move`].
//!
//! `w.guid` handing out the same ids again on a redo (`seq`) belongs to the editor's undo stack here, not to the writer.

use std::collections::HashSet;

use cc_io_ifc::model::Id;

use crate::api::{JsErr, R};
use crate::draw::levels::{Level, read_levels};
use crate::draw::openings::{OpeningChange, read_openings, update_opening};
use crate::draw::slabs::{read_derived, sync_derived};
use crate::draw::wall_assemblies::{assert_assemblies_editable, read_materials, validate_assembly, write_assembly};
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_write::{
    Hooks, NewWall, UpdateOpts, WallChanges, add_wall, move_adopted_openings, regen_attached, regen_walls, update_wall, wall_levels_passed,
};
use crate::draw::writer::{W, key_err};
use crate::pin_core::{pin_err_key, set_pin_skipped};
use serde_json::Value as J;

/// One door or window as `afterWallMove` needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenRow {
    pub guid: String,
    pub wall_guid: String,
    pub offset: f64,
}

/// The follow-ups `op` runs after a change, in the JavaScript's order (see the module comment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    /// before the change: the snapshots (stacks MW.823, hosted walls MW.1653, curtain levels MW.1675)
    Begin,
    KeepStacks,
    KeepHosted,
    /// MW.286: what a run made while a design option is edited belongs to it
    CommitHooks,
    /// a Library door or window standing where a wall now runs goes into it (the host answers [`OpHost::adopt_library_openings`])
    AdoptLibraryOpenings,
    DimHolds,
    CurtainLevels,
    CurtainCorners,
    WallDimensions,
    PlanAnnos,
    ClassDefaults,
    UnsyncJoins,
    Spaces,
    FinishCoverings,
    PlacedRooms,
    FamilyHosts,
    FamilyCuts,
    BeamSystems,
    BeamCuts,
    Joins,
    /// MW.492: numbering never stops a change (its error is dropped)
    Numbers,
}
/// What `op` runs after the change, in order.
pub const FOLLOW_ORDER: [Follow; 19] = [
    Follow::KeepStacks,
    Follow::KeepHosted,
    Follow::CommitHooks,
    Follow::AdoptLibraryOpenings,
    Follow::DimHolds,
    Follow::CurtainLevels,
    Follow::CurtainCorners,
    Follow::WallDimensions,
    Follow::PlanAnnos,
    Follow::ClassDefaults,
    Follow::UnsyncJoins,
    Follow::Spaces,
    Follow::FinishCoverings,
    Follow::PlacedRooms,
    Follow::FamilyHosts,
    Follow::FamilyCuts,
    Follow::BeamSystems,
    Follow::BeamCuts,
    Follow::Joins,
];

/// What the host brings to `op` (every method has the not-ported default).
pub trait OpHost {
    /// `readOpenings(w, null, walls)`, reduced to what the wall changes need (default: the 0.5 reader)
    fn read_openings(&mut self, w: &mut W<'_>, walls: &[ModelWall]) -> R<Vec<OpenRow>> {
        let plain: Vec<_> = walls.iter().map(|x| x.base.clone()).collect();
        Ok(read_openings(w, None, &plain)?
            .into_iter()
            .map(|o| OpenRow { guid: o.guid, wall_guid: o.wall_guid, offset: o.offset })
            .collect())
    }
    /// `updateOpening(w, guid, { offset })` (default: the 0.5 writer)
    fn set_opening_offset(&mut self, w: &mut W<'_>, guid: &str, offset: f64) -> R<()> {
        update_opening(w, guid, &OpeningChange { offset: Some(offset), ..Default::default() })?;
        Ok(())
    }
    /// `syncResidential(w, storey)`: the wall framing follows its doors and windows
    fn sync_residential(&mut self, _w: &mut W<'_>, _storey: Id) -> R<()> {
        Ok(())
    }
    /// the Shape hooks' `afterMove(w, before, after, guids)`: wall openings keep their place too
    fn shape_after_move(&mut self, w: &mut W<'_>, before: &[ModelWall], after: &[ModelWall], guids: &[String]) -> R<()> {
        crate::draw::wall_openings::after_move(w, before, after, guids)
    }
    /// `adoptLibraryOpenings(w)` → the walls it put openings into
    fn adopt_library_openings(&mut self, _w: &mut W<'_>) -> R<Vec<String>> {
        Ok(Vec::new())
    }
    /// one of the follow-ups
    fn follow(&mut self, _w: &mut W<'_>, _step: Follow) -> R<()> {
        Ok(())
    }
}
/// A host that does nothing beyond the defaults.
pub struct PlainHost;
impl OpHost for PlainHost {}

/// What the wall functions run with: the writer's Shape / quantity hooks, the host, and `starterLod` (new-policy.js).
pub struct Ctx<'h> {
    pub wall: Hooks<'h>,
    pub host: &'h mut dyn OpHost,
    pub starter_lod: Option<i64>,
}

/// `op(fn)` run inside an open writer: the checks and snapshots, the change, the follow-ups.
pub fn op<T>(w: &mut W<'_>, ctx: &mut Ctx<'_>, f: impl FnOnce(&mut W<'_>, &mut Ctx<'_>) -> R<T>) -> R<T> {
    assert_assemblies_editable(w)?;
    read_materials(w, &[])?;
    ctx.host.follow(w, Follow::Begin)?;
    let stacks = crate::draw::wall_stack_ops::stack_snapshot(w)?; // MW.823
    let hosts = crate::draw::wall_host_ops::host_snapshot(w)?; // MW.1653: walls hosted on walls
    let result = f(w, ctx)?;
    for step in FOLLOW_ORDER {
        if step == Follow::KeepStacks {
            crate::draw::wall_stack_ops::keep_stacks(w, ctx, stacks.as_ref())?;
            continue;
        }
        if step == Follow::KeepHosted {
            crate::draw::wall_host_ops::keep_hosted(w, ctx, Some(&hosts))?;
            continue;
        }
        if step == Follow::AdoptLibraryOpenings {
            let took = ctx.host.adopt_library_openings(w)?;
            if !took.is_empty() {
                after_openings(w, ctx, &took)?;
            }
            continue;
        }
        ctx.host.follow(w, step)?;
    }
    let _ = ctx.host.follow(w, Follow::Numbers);
    Ok(result)
}

fn unique(storeys: impl IntoIterator<Item = Option<Id>>) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    for s in storeys.into_iter().flatten() {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// `afterOpenings(w, guids)`: after doors / windows changed in these walls: the walls, then what follows them.
pub fn after_openings(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<()> {
    let walls = read_model_walls(w, None)?;
    let mut storeys: Vec<Id> = Vec::new();
    for g in guids {
        if let Some(x) = walls.iter().find(|y| &y.base.guid == g) {
            regen_walls(w, x.base.storey, Some(std::slice::from_ref(g)), &mut ctx.wall)?;
            if let Some(s) = x.base.storey
                && !storeys.contains(&s)
            {
                storeys.push(s);
            }
        }
    }
    for st in storeys {
        ctx.host.sync_residential(w, st)?;
    }
    Ok(())
}

/// `regenAll(w)`: every storey's walls again (after a level change) → how many.
pub fn regen_all(w: &mut W<'_>, ctx: &mut Ctx<'_>) -> R<usize> {
    let mut n = 0;
    for l in read_levels(w)? {
        n += regen_walls(w, Some(l.id), None, &mut ctx.wall)?;
        sync_derived(w, l.id)?;
    }
    Ok(n)
}

/// `settle(w, storeys, force)`: after walls changed on these storeys: joins, then rooms / floors / ceilings / roofs that follow them.
pub fn settle(w: &mut W<'_>, ctx: &mut Ctx<'_>, storeys: &[Option<Id>], force: Option<&[String]>) -> R<()> {
    let set = unique(storeys.iter().copied());
    for &s in &set {
        regen_walls(w, Some(s), force, &mut ctx.wall)?;
        sync_derived(w, s)?;
    }
    // 0.7 BIM-MLWALL: the levels above a changed one are brought up to date when they hold rooms, floors or ceilings of their own or a
    // wall now passes them
    let levels: Vec<Level> = read_levels(w)?;
    if levels.len() > 1 && !set.is_empty() {
        let lowest = set.iter().filter_map(|s| levels.iter().position(|l| l.id == *s)).min();
        if let Some(lowest) = lowest
            && lowest < levels.len() - 1
        {
            let d = read_derived(w)?;
            let walls = read_model_walls(w, None)?;
            let have: HashSet<Option<u64>> = d
                .spaces
                .iter()
                .map(|x| x.storey)
                .chain(d.floors.iter().map(|x| x.storey))
                .chain(d.ceilings.iter().map(|x| x.storey))
                .map(|s| s.map(f64::to_bits))
                .collect();
            let mut passed: HashSet<u64> = HashSet::new();
            for x in &walls {
                if x.base.storey.is_some_and(|s| set.contains(&s)) {
                    for l in wall_levels_passed(x, &levels) {
                        passed.insert(l.id.to_bits());
                    }
                }
            }
            for l in &levels[lowest + 1..] {
                if !set.contains(&l.id) && (passed.contains(&l.id.to_bits()) || have.contains(&Some(l.id.to_bits()))) {
                    sync_derived(w, l.id)?;
                }
            }
        }
    }
    regen_attached(w, &mut ctx.wall)?;
    Ok(())
}

/// `afterWallMove(w, before, ops0, guids, rethick)`: doors and windows of walls that moved or changed: the same place in the world when a
/// wall end slid along its line; made again for a new thickness; fitted into a shorter wall (or the change is refused).
pub fn after_wall_move(w: &mut W<'_>, ctx: &mut Ctx<'_>, before: &[ModelWall], ops0: &[OpenRow], guids: &[String], rethick: bool) -> R<()> {
    let after = read_model_walls(w, None)?;
    for g in guids {
        let (Some(a), Some(b)) = (before.iter().find(|x| &x.base.guid == g), after.iter().find(|x| &x.base.guid == g)) else { continue };
        let (a, b) = (&a.base, &b.base);
        let u_a = [(a.b[0] - a.a[0]) / a.len, (a.b[1] - a.a[1]) / a.len];
        let u_b = [(b.b[0] - b.a[0]) / b.len, (b.b[1] - b.a[1]) / b.len];
        let same_line = (u_a[0] * u_b[1] - u_a[1] * u_b[0]).abs() < 1e-9 && u_a[0] * u_b[0] + u_a[1] * u_b[1] > 0.0;
        let shift = if same_line { (b.a[0] - a.a[0]) * u_a[0] + (b.a[1] - a.a[1]) * u_a[1] } else { 0.0 };
        let moved = shift.abs() > 1e-6 || (a.len - b.len).abs() > 1e-6 || (a.t - b.t).abs() > 1e-6 || rethick;
        if !moved {
            continue;
        }
        for o in ops0.iter().filter(|o| &o.wall_guid == g) {
            ctx.host.set_opening_offset(w, &o.guid, o.offset - shift)?;
        }
        if shift.abs() > 1e-6 || b.len < a.len - 1e-6 {
            let Some(bw) = after.iter().find(|x| &x.base.guid == g) else { continue };
            move_adopted_openings(w, bw, shift)?;
        }
    }
    ctx.host.shape_after_move(w, before, &after, guids)
}

/// `rejoinAssemblyCorners(w, before, changed)`: the final axes intersected, after every instance has its new core offset → the walls changed.
pub fn rejoin_assembly_corners(w: &mut W<'_>, ctx: &mut Ctx<'_>, before: &[ModelWall], changed: &[String]) -> R<Vec<String>> {
    let mut changed_set: Vec<String> = Vec::new();
    for g in changed {
        if !changed_set.contains(g) {
            changed_set.push(g.clone());
        }
    }
    let after = read_model_walls(w, None)?;
    struct Node<'a> {
        p: [f64; 2],
        storey: Option<u64>,
        ends: Vec<(&'a ModelWall, bool)>,
    }
    let mut nodes: Vec<Node<'_>> = Vec::new();
    for wall in before {
        let storey = wall.base.storey.map(f64::to_bits);
        for (is_a, p) in [(true, wall.base.a), (false, wall.base.b)] {
            let (x, y) = (p[0].floor(), p[1].floor());
            // the 3 x 3 buckets around the point, dx then dy; a bucket's nodes in the order they were made; the first within 1 mm
            let mut found = None;
            'scan: for dx in -1..=1 {
                for dy in -1..=1 {
                    let (bx, by) = (x + f64::from(dx), y + f64::from(dy));
                    for (i, n) in nodes.iter().enumerate() {
                        if n.storey == storey && n.p[0].floor() == bx && n.p[1].floor() == by && (n.p[0] - p[0]).hypot(n.p[1] - p[1]) <= 1.0
                        {
                            found = Some(i);
                            break 'scan;
                        }
                    }
                }
            }
            match found {
                Some(i) => nodes[i].ends.push((wall, is_a)),
                None => nodes.push(Node { p, storey, ends: vec![(wall, is_a)] }),
            }
        }
    }
    // guid -> the end points to move to (insertion order)
    let mut edits: Vec<(String, Option<[f64; 2]>, Option<[f64; 2]>)> = Vec::new();
    for node in &nodes {
        if node.ends.len() != 2 || !node.ends.iter().any(|(wl, _)| changed_set.contains(&wl.base.guid)) {
            continue;
        }
        let ((wa, ea), (wb, eb)) = (node.ends[0], node.ends[1]);
        let (Some(a), Some(b)) = (after.iter().find(|x| x.base.guid == wa.base.guid), after.iter().find(|x| x.base.guid == wb.base.guid))
        else {
            continue;
        };
        if a.bulge != 0.0 || b.bulge != 0.0 {
            continue;
        }
        let (a, b) = (&a.base, &b.base);
        let u = [a.b[0] - a.a[0], a.b[1] - a.a[1]];
        let v = [b.b[0] - b.a[0], b.b[1] - b.a[1]];
        let cross = u[0] * v[1] - u[1] * v[0];
        if cross.abs() < 1e-9 * a.len * b.len {
            continue;
        }
        let s = ((b.a[0] - a.a[0]) * v[1] - (b.a[1] - a.a[1]) * v[0]) / cross;
        let p = [a.a[0] + s * u[0], a.a[1] + s * u[1]];
        if (p[0] - node.p[0]).hypot(p[1] - node.p[1]) > 4.0 * a.t.max(b.t) {
            continue;
        }
        for (g, is_a) in [(&wa.base.guid, ea), (&wb.base.guid, eb)] {
            let k = match edits.iter().position(|e| &e.0 == g) {
                Some(k) => k,
                None => {
                    edits.push((g.clone(), None, None));
                    edits.len() - 1
                }
            };
            if is_a {
                edits[k].1 = Some(p);
            } else {
                edits[k].2 = Some(p);
            }
        }
    }
    for (guid, a, b) in edits {
        let ch = WallChanges { a: a.map(|p| p.to_vec()), b: b.map(|p| p.to_vec()), ..Default::default() };
        update_wall(w, &guid, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, ctx.starter_lod)?;
        if !changed_set.contains(&guid) {
            changed_set.push(guid);
        }
    }
    Ok(changed_set)
}

/// What `saveWallAssembly` hands back: `{ id, ids, typeId }`.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedAssembly {
    pub id: Option<Id>,
    pub ids: Vec<Id>,
    pub type_id: Id,
}

/// `saveWallAssembly(input, assign)` inside an open writer: a project type edited, with all its instances, as one change.
/// The body of [`save_wall_assembly`] without `op`'s frame.
pub fn save_wall_assembly_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, input: &J, assign: &[String]) -> R<SavedAssembly> {
    let recipe = validate_assembly(input)?;
    let before = read_model_walls(w, None)?;
    let openings = ctx.host.read_openings(w, &before)?;
    let type_guid = w.guid().val_str().unwrap_or_default();
    let result = write_assembly(w, &recipe, Some(&type_guid))?;
    let key = recipe.get("key").and_then(J::as_str).unwrap_or_default().to_string();
    let affected: Vec<&ModelWall> = before.iter().filter(|x| x.base.type_key == key || assign.contains(&x.base.guid)).collect();
    for wall in &affected {
        let ch = WallChanges { type_key: Some(key.clone()), refresh_type: true, ..Default::default() };
        update_wall(w, &wall.base.guid, &ch, &UpdateOpts { carry_joined: false, previous_type: wall.assembly.clone() }, ctx.starter_lod)?;
    }
    let guids = rejoin_assembly_corners(w, ctx, &before, &affected.iter().map(|x| x.base.guid.clone()).collect::<Vec<_>>())?;
    after_wall_move(w, ctx, &before, &openings, &guids, true)?;
    settle(w, ctx, &affected.iter().map(|x| x.base.storey).collect::<Vec<_>>(), None)?;
    Ok(SavedAssembly { id: affected.first().map(|x| x.base.id), ids: affected.iter().map(|x| x.base.id).collect(), type_id: result.id })
}
pub fn save_wall_assembly(w: &mut W<'_>, ctx: &mut Ctx<'_>, input: &J, assign: &[String]) -> R<SavedAssembly> {
    validate_assembly(input)?;
    op(w, ctx, |w, ctx| save_wall_assembly_inner(w, ctx, input, assign))
}

/// One segment of `drawWalls`.
#[derive(Clone, Debug, Default)]
pub struct Seg {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub type_key: Option<String>,
    pub ext_side: Option<String>,
    pub guid: Option<String>,
    pub bulge: f64,
    pub justification: Option<String>,
}
/// `drawWalls({ storey, segs, typeKey, baseOffset, topLevel, topOffset, height, extSide })` inside an open writer → the walls made, in order
/// (`[guid, id]`).
/// The body of [`draw_walls`] without `op`'s frame.
pub fn draw_walls_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, storey: &str, segs: &[Seg], proto: &NewWall) -> R<Vec<(String, Id)>> {
    let mut list: Vec<Seg> = segs.to_vec();
    for s in &mut list {
        if s.guid.is_none() {
            s.guid = Some(w.guid().val_str().unwrap_or_default());
        }
    }
    let st = w.by_guid(storey)?.ok_or_else(|| key_err("model.err.nolevel"))?;
    let mut made: Vec<(String, Id)> = Vec::new();
    for s in &list {
        let mut n = proto.clone();
        n.storey = st;
        n.a = s.a;
        n.b = s.b;
        if let Some(k) = s.type_key.as_ref().filter(|k| !k.is_empty()) {
            n.type_key = k.clone();
        }
        if let Some(k) = s.ext_side.as_ref().filter(|k| !k.is_empty()) {
            n.ext_side = k.clone();
        }
        n.guid = s.guid.clone();
        n.bulge = if s.bulge.is_nan() { 0.0 } else { s.bulge };
        n.justification = s.justification.clone().filter(|j| !j.is_empty()).unwrap_or_else(|| "center".into());
        let (id, guid) = add_wall(w, &n, ctx.starter_lod)?;
        if let Some(m) = made.iter_mut().find(|m| m.0 == guid) {
            m.1 = id;
        } else {
            made.push((guid, id));
        }
    }
    settle(w, ctx, &[Some(st)], None)?;
    Ok(made)
}
pub fn draw_walls(w: &mut W<'_>, ctx: &mut Ctx<'_>, storey: &str, segs: &[Seg], proto: &NewWall) -> R<Vec<(String, Id)>> {
    op(w, ctx, |w, ctx| draw_walls_inner(w, ctx, storey, segs, proto))
}

/// `changeWalls(guids, changes)` inside an open writer: several walls the same way → the ids found.
/// The body of [`change_walls`] without `op`'s frame → the ids found and how many walls were pinned.
pub fn change_walls_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String], changes: &WallChanges) -> R<(Vec<Id>, u32)> {
    let all = read_model_walls(w, None)?;
    let ops0 = ctx.host.read_openings(w, &all)?;
    let mut storeys: Vec<Option<Id>> = Vec::new();
    let (mut skipped, mut last): (u32, Option<JsErr>) = (0, None);
    for g in guids {
        let Some(wall) = all.iter().find(|x| &x.base.guid == g) else { continue };
        match update_wall(w, g, changes, &UpdateOpts { carry_joined: false, previous_type: None }, ctx.starter_lod) {
            Ok(_) => {}
            Err(e) if pin_err_key(&e).as_deref() == Some("model.pin.err.prop") => {
                skipped += 1;
                last = Some(e);
                continue;
            }
            Err(e) => return Err(e),
        }
        storeys.push(wall.base.storey);
    }
    if let Some(e) = last
        && unique(storeys.iter().copied()).is_empty()
    {
        return Err(e);
    }
    set_pin_skipped(skipped);
    let rethick =
        changes.type_key.as_deref().is_some_and(|k| !k.is_empty()) || !matches!(changes.taper, crate::draw::wall_write::TaperChange::Unset);
    after_wall_move(w, ctx, &all, &ops0, guids, rethick)?;
    settle(w, ctx, &storeys, Some(guids))?;
    let mut ids = Vec::new();
    for g in guids {
        if let Some(id) = w.by_guid(g)? {
            ids.push(id);
        }
    }
    Ok((ids, skipped))
}
pub fn change_walls(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String], changes: &WallChanges) -> R<Vec<Id>> {
    op(w, ctx, |w, ctx| change_walls_inner(w, ctx, guids, changes)).map(|r| r.0)
}

/// `changeWall(guid, changes, opts)` inside an open writer: one wall; walls joined at a moved end move with it. `hold` is `holdPlan` of
/// wall-tools.js (0.9 WT.3 / WT.7: the walls held to it follow; a lock it would break refuses): given the walls before and the moves done
/// (`guid -> (a, b)`), it names the further moves (not ported: the host brings it, `None` = no locks).
pub type HoldPlan<'p> =
    &'p mut dyn FnMut(&mut W<'_>, &[ModelWall], &[(String, [f64; 2], [f64; 2])], &str) -> R<Vec<(String, [f64; 2], [f64; 2])>>;
/// The body of [`change_wall`] without `op`'s frame.
pub fn change_wall_inner(
    w: &mut W<'_>,
    ctx: &mut Ctx<'_>,
    guid: &str,
    changes: &WallChanges,
    opts: &UpdateOpts,
    hold: Option<HoldPlan<'_>>,
) -> R<Option<Id>> {
    let before = read_model_walls(w, None)?;
    let wall = before.iter().find(|x| x.base.guid == guid).cloned().ok_or_else(|| key_err("model.err.nowall"))?;
    let ops0 = ctx.host.read_openings(w, &before)?;
    let mut guids = update_wall(w, guid, changes, opts, ctx.starter_lod)?;
    let moves_shape = changes.a.is_some()
        || changes.b.is_some()
        || changes.type_key.as_deref().is_some_and(|k| !k.is_empty())
        || changes.justification.as_deref().is_some_and(|k| !k.is_empty())
        || changes.ext_side.as_deref().is_some_and(|k| !k.is_empty())
        || !matches!(changes.taper, crate::draw::wall_write::TaperChange::Unset);
    if moves_shape && let Some(hold) = hold {
        let after = read_model_walls(w, None)?;
        let done: Vec<(String, [f64; 2], [f64; 2])> =
            guids.iter().filter_map(|g| after.iter().find(|x| &x.base.guid == g).map(|x| (g.clone(), x.base.a, x.base.b))).collect();
        let more = hold(w, &before, &done, guid)?;
        for (g, a, b) in more {
            if done.iter().any(|d| d.0 == g) {
                continue;
            }
            let ch = WallChanges { a: Some(a.to_vec()), b: Some(b.to_vec()), ..Default::default() };
            update_wall(w, &g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, ctx.starter_lod)?;
            guids.push(g);
        }
    }
    let rethick =
        changes.type_key.as_deref().is_some_and(|k| !k.is_empty()) || !matches!(changes.taper, crate::draw::wall_write::TaperChange::Unset);
    after_wall_move(w, ctx, &before, &ops0, &guids, rethick)?;
    settle(w, ctx, &[wall.base.storey], Some(&guids))?;
    w.by_guid(guid)
}
pub fn change_wall(
    w: &mut W<'_>,
    ctx: &mut Ctx<'_>,
    guid: &str,
    changes: &WallChanges,
    opts: &UpdateOpts,
    hold: Option<HoldPlan<'_>>,
) -> R<Option<Id>> {
    op(w, ctx, |w, ctx| change_wall_inner(w, ctx, guid, changes, opts, hold))
}
