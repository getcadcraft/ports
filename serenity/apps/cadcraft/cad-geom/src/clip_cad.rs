//! clip-cad.js (CadCraft 0.17.0, VX.6): clipping masks in a drawing: make, release and ask about masks, and keep a set together (a click or a
//! window on any member or shape selects the whole set: an expand hook). The record and the rules are [`crate::vectorfx`]; the shape's
//! outline is [`crate::clip_geom`].
//!
//! What counts as a shape: any closed object (circle, closed polyline with arcs, closed ellipse, closed spline, a hatch: its loops, a loop
//! inside an odd number of the others is a hole). An object in a GROUP stands for the group's outline: the group's hatches when it has any,
//! else its closed objects: the clip is their union. [`shape_set`] says which.
//!
//! Not here: `setEdit` / `editing` (the view's "editing this mask" state, `doc.clipEdit`, with its `clipedit` event: the caller keeps it and
//! clears it when [`release_mask`] frees the mask being edited). `clipCopyHook` (a copy of a whole mask is a new mask) is [`clip_copy_hook`],
//! a pass of `Doc::change` ([`cc_cad::doc::install_op_hook`]); [`install_hooks`] turns it and the expand hook on.

use cc_cad::doc::{EntOp, MODEL, SpaceId};
use cc_cad::entity::Entity;
use cc_cad::groups::{groups_of, list_groups, pick_style};
use cc_cad::{Doc, DocError};

use crate::clip_geom::shape_loops;
use crate::vectorfx::{CLIP_APP, Clip, Plan, clips_of, drop_clip, new_mask_id, plan_masks, set_clip, with_clips};

/// The objects of the space in order, and the plan of its masks.
fn plan_of(doc: &Doc, sp: SpaceId) -> Option<(Plan, Vec<Option<u64>>)> {
    let list: Vec<&Entity> = doc.space_entities(sp).collect();
    let ids = list.iter().map(|e| e.id).collect();
    plan_masks(&list).map(|p| (p, ids))
}

fn has_clip(e: &Entity) -> bool {
    e.get("xd").and_then(|x| x.get(CLIP_APP)).is_some_and(|v| cc_cad::js::truthy(Some(v)))
}

/// `shapeSet(doc, id, map)`: the objects that stand for `id` as a mask's shape (empty = not a shape).
pub fn shape_set(doc: &Doc, id: u64, sp: SpaceId) -> Vec<u64> {
    let Some(e) = doc.get_in(sp, id) else { return Vec::new() };
    if e.typ() == "viewport" {
        return Vec::new();
    }
    let mut mates: Vec<u64> = Vec::new();
    let groups = list_groups(doc, sp);
    for g in groups_of(e) {
        if g.name.starts_with("*R") {
            continue;
        }
        if let Some(gr) = groups.iter().find(|x| x.name == g.name)
            && gr.ids.len() > 1
        {
            for m in &gr.ids {
                if !mates.contains(m) {
                    mates.push(*m);
                }
            }
        }
    }
    let shapeable = |m: u64| doc.get_in(sp, m).is_some_and(|e| shape_loops(e).is_some());
    if !mates.is_empty() {
        let hatches: Vec<u64> =
            mates.iter().copied().filter(|m| doc.get_in(sp, *m).is_some_and(|e| e.typ() == "hatch") && shapeable(*m)).collect();
        if !hatches.is_empty() {
            return hatches;
        }
        let closed: Vec<u64> = mates.iter().copied().filter(|m| shapeable(*m)).collect();
        if !closed.is_empty() {
            return closed;
        }
    }
    if shapeable(id) { vec![id] } else { Vec::new() }
}

/// `setOf(plan, maskId)`: the ids of a mask's shapes and members.
fn set_of(plan: &Plan, ids: &[Option<u64>], mask: &str) -> Vec<u64> {
    plan.mask(mask)
        .map_or_else(Vec::new, |m| m.shapes.iter().chain(m.members.iter()).filter_map(|i| ids.get(*i).copied().flatten()).collect())
}

fn push_new(out: &mut Vec<u64>, id: u64) -> bool {
    if out.contains(&id) {
        false
    } else {
        out.push(id);
        true
    }
}

/// `maskMates(doc, ids, map)`: every object of every mask the given objects are in (and the masks those are in, and so on).
pub fn mask_mates(doc: &Doc, ids: &[u64], sp: SpaceId) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for id in ids {
        push_new(&mut out, *id);
    }
    let any = ids.iter().any(|id| doc.get_in(sp, *id).is_some_and(has_clip));
    let Some((plan, plan_ids)) = any.then(|| plan_of(doc, sp)).flatten() else { return out };
    let mut seen: Vec<String> = Vec::new();
    let mut todo: Vec<u64> = ids.to_vec();
    while !todo.is_empty() {
        let mut next: Vec<u64> = Vec::new();
        for id in &todo {
            let Some(e) = doc.get_in(sp, *id).filter(|e| has_clip(e)) else { continue };
            for c in clips_of(e) {
                if seen.contains(&c.id) || plan.mask(&c.id).is_none() {
                    continue;
                }
                seen.push(c.id.clone());
                for m in set_of(&plan, &plan_ids, &c.id) {
                    if doc.get_in(sp, m).is_some_and(|o| doc.editable(o)) && !out.contains(&m) {
                        out.push(m);
                        next.push(m);
                    }
                }
            }
        }
        todo = next;
    }
    // the groups of what came with it (an add-on object is a hatch and splines tied by a group: its shape comes with its whole outline)
    if pick_style() & 1 != 0 {
        for id in out.clone() {
            let Some(e) = doc.get_in(sp, id) else { continue };
            if !e.get("xd").is_some_and(|x| x.get(cc_cad::groups::APP).is_some_and(|v| !v.is_null())) || ids.contains(&id) {
                continue;
            }
            let groups = list_groups(doc, sp);
            for g in groups_of(e) {
                if let Some(gr) = groups.iter().find(|x| x.name == g.name).filter(|x| x.selectable) {
                    for m in &gr.ids {
                        if doc.get_in(sp, *m).is_some_and(|o| doc.editable(o)) {
                            push_new(&mut out, *m);
                        }
                    }
                }
            }
        }
    }
    out
}

/// The expand hook (`expandHooks.add`): a click on one object of a mask selects the whole set.
fn expand(doc: &Doc, ids: Vec<u64>, sp: SpaceId) -> Vec<u64> {
    mask_mates(doc, &ids, sp)
}
/// `expandHooks.add((doc, ids, map) => maskMates(doc, ids, map))`: once at start.
pub fn install_expand_hook() {
    cc_cad::groups::add_expand_hook(expand);
}

/// The `Math.random` of the copy hook: new on every call (a test replaces it with [`with_random`]).
pub(crate) fn random_unit() -> f64 {
    static FRESH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(v) = RANDOM.with(|r| r.borrow_mut().as_mut().map(|f| f())) {
        return v;
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut x = u64::try_from(t & u128::from(u64::MAX)).unwrap_or(0)
        ^ FRESH.fetch_add(0x9E37_79B9_7F4A_7C15, std::sync::atomic::Ordering::Relaxed).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 29;
    (x >> 11) as f64 / 9_007_199_254_740_992.0
}
type RandomFn = Box<dyn FnMut() -> f64>;
thread_local! {
    static RANDOM: std::cell::RefCell<Option<RandomFn>> = const { std::cell::RefCell::new(None) };
}
/// Run `f` with the copy hook's random numbers taken from `source` on this thread (the JavaScript's tests fix `Math.random` the same way).
pub fn with_random<R>(source: RandomFn, f: impl FnOnce() -> R) -> R {
    let old = RANDOM.with(|r| r.borrow_mut().replace(source));
    let out = f();
    RANDOM.with(|r| *r.borrow_mut() = old);
    out
}

/// `clipCopyHook(doc, ops)`: a change that adds as many objects of a mask as the mask had (a COPY, a paste, an array) gives each full set a
/// mask id of its own, so the copy is a new independent mask. A lone object added with the id (a copy of one member through the add-on API)
/// stays in the mask.
pub fn clip_copy_hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    // space -> mask id -> [object] (in order of first sight)
    type ByMask = Vec<(String, Vec<Entity>)>;
    let mut added: Vec<(SpaceId, ByMask)> = Vec::new();
    for (n, op) in ops.iter().enumerate() {
        if op.before.is_some() {
            continue;
        }
        let Some(after) = &op.after else { continue };
        // `op.map.get(op.id) === op.after`: the object this op made is still the one in the space (a later operation of the change on the same
        // id replaced or removed it). The Rust operations carry the object as it is now, so a later operation on the id is the test.
        let replaced = ops.iter().skip(n + 1).any(|o| o.space == op.space && o.id == op.id);
        if !has_clip(after) || replaced || doc.get_in(op.space, op.id) != Some(after) {
            continue;
        }
        let si = match added.iter().position(|(s, _)| *s == op.space) {
            Some(i) => i,
            None => {
                added.push((op.space, Vec::new()));
                added.len() - 1
            }
        };
        let Some((_, by)) = added.get_mut(si) else { continue };
        for c in clips_of(after) {
            match by.iter_mut().find(|(n, _)| *n == c.id) {
                Some((_, v)) => v.push(after.clone()),
                None => by.push((c.id, vec![after.clone()])),
            }
        }
    }
    for (space, by) in added {
        if !(space == MODEL || doc.layouts.iter().any(|l| l.space == space)) {
            continue;
        }
        let mut have: Vec<(String, usize)> = Vec::new();
        for e in doc.space_entities(space).filter(|e| has_clip(e)) {
            for c in clips_of(e) {
                match have.iter_mut().find(|(n, _)| *n == c.id) {
                    Some((_, k)) => *k += 1,
                    None => have.push((c.id, 1)),
                }
            }
        }
        let mut taken: Vec<String> = have.iter().map(|(n, _)| n.clone()).collect();
        for (id, ents) in by {
            let had = have.iter().find(|(n, _)| *n == id).map_or(0, |(_, k)| *k);
            // objects the mask had before this change
            let before = had.saturating_sub(ents.len());
            if before < 1 || ents.len() % before != 0 {
                continue;
            }
            for chunk in ents.chunks(before) {
                let fresh = new_mask_id(&taken, &mut random_unit);
                taken.push(fresh.clone());
                for e in chunk {
                    let Some(eid) = e.id else { continue };
                    let Some(cur) = doc.get_in(space, eid).cloned() else { continue };
                    let list: Vec<Clip> =
                        clips_of(&cur).into_iter().map(|c| if c.id == id { Clip { id: fresh.clone(), ..c } } else { c }).collect();
                    doc.update_in(eid, with_clips(&cur, &list), space)?;
                }
            }
        }
    }
    Ok(())
}

/// What clip-cad.js does when it loads: `expandHooks.add(maskMates)` and `Doc.editHooks.add(clipCopyHook)` (once each).
pub fn install_hooks() {
    install_expand_hook();
    cc_cad::doc::install_op_hook(clip_copy_hook);
}

/// What [`make_mask`] made, or why not (`error`: 'shape', 'members' or 'cycle').
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    Mask { id: String, shapes: Vec<u64>, members: Vec<u64> },
    Error(&'static str),
}

/// `makeMask(doc, shapeId, memberIds, { showShape })` (inside a change it joins it; else one undo step).
pub fn make_mask(
    doc: &mut Doc,
    shape_id: u64,
    member_ids: &[u64],
    show_shape: bool,
    sp: SpaceId,
    random: &mut dyn FnMut() -> f64,
) -> Result<Made, DocError> {
    let shapes = shape_set(doc, shape_id, sp);
    if shapes.is_empty() {
        return Ok(Made::Error("shape"));
    }
    let mut members: Vec<u64> = Vec::new();
    for id in member_ids {
        if !shapes.contains(id) && doc.get_in(sp, *id).is_some_and(|e| e.typ() != "viewport") {
            push_new(&mut members, *id);
        }
    }
    if members.is_empty() {
        return Ok(Made::Error("members"));
    }
    // a member that is already in a mask brings its whole set (a mask inside a mask)
    members = mask_mates(doc, &members, sp);
    if members.iter().any(|id| shapes.contains(id)) {
        return Ok(Made::Error("cycle"));
    }
    let mut taken: Vec<String> = Vec::new();
    for e in doc.space_entities(sp) {
        for c in clips_of(e) {
            if !taken.contains(&c.id) {
                taken.push(c.id);
            }
        }
    }
    let id = new_mask_id(&taken, random);
    doc.change("CLIPMASK", |d| {
        for s in &shapes {
            if let Some(e) = d.get_in(sp, *s).cloned() {
                d.update_in(*s, set_clip(&e, &id, true, show_shape), sp)?;
            }
        }
        for m in &members {
            if let Some(e) = d.get_in(sp, *m).cloned() {
                d.update_in(*m, set_clip(&e, &id, false, false), sp)?;
            }
        }
        Ok(())
    })?;
    Ok(Made::Mask { id, shapes, members })
}

/// What a mask is made of (`maskOf`).
#[derive(Clone, Debug, PartialEq)]
pub struct MaskInfo {
    pub mask: String,
    pub shape: u64,
    pub shapes: Vec<u64>,
    pub members: Vec<u64>,
    pub show_shape: bool,
    pub parent: Option<String>,
    pub depth: usize,
}

/// A mask by its id, or an object by its id (its own mask).
#[derive(Clone, Copy, Debug)]
pub enum MaskRef<'a> {
    Mask(&'a str),
    Object(u64),
}

/// `asMask(doc, map, ref)` as a [`MaskInfo`] (and the plan's ids).
fn as_mask(doc: &Doc, sp: SpaceId, r: MaskRef<'_>) -> Option<MaskInfo> {
    let (plan, ids) = plan_of(doc, sp)?;
    let m = match r {
        MaskRef::Mask(id) if plan.mask(id).is_some() => plan.mask(id)?,
        MaskRef::Mask(_) => return None,
        MaskRef::Object(id) => {
            let at = ids.iter().position(|x| *x == Some(id))?;
            // directMask: the innermost it is a member of, else the one it is a shape of
            match plan.level(at) {
                Some(l) => l,
                None => *plan.shape_of(at).first()?,
            }
        }
    };
    let to_ids = |v: &[usize]| -> Vec<u64> { v.iter().filter_map(|i| ids.get(*i).copied().flatten()).collect() };
    let shapes = to_ids(&m.shapes);
    Some(MaskInfo {
        mask: m.id.clone(),
        shape: *shapes.first()?,
        shapes,
        members: to_ids(&m.members),
        show_shape: m.show,
        parent: m.parent.clone(),
        depth: m.depth,
    })
}

/// `maskOf(doc, ref, map)`.
pub fn mask_of(doc: &Doc, r: MaskRef<'_>, sp: SpaceId) -> Option<MaskInfo> {
    as_mask(doc, sp, r)
}

/// `releaseMask(doc, ref, map)` → the objects freed (the caller clears its own "editing this mask" state when it was this one).
pub fn release_mask(doc: &mut Doc, r: MaskRef<'_>, sp: SpaceId) -> Result<Vec<u64>, DocError> {
    let Some(m) = as_mask(doc, sp, r) else { return Ok(Vec::new()) };
    let ids: Vec<u64> = m.shapes.iter().chain(m.members.iter()).copied().collect();
    doc.change("CLIPMASK", |d| {
        for id in &ids {
            if let Some(e) = d.get_in(sp, *id).cloned() {
                d.update_in(*id, drop_clip(&e, &m.mask), sp)?;
            }
        }
        Ok(())
    })?;
    Ok(ids)
}

/// `listMasks(doc, map)`.
pub fn list_masks(doc: &Doc, sp: SpaceId) -> Vec<MaskInfo> {
    let Some((plan, _)) = plan_of(doc, sp) else { return Vec::new() };
    plan.masks.iter().filter_map(|m| as_mask(doc, sp, MaskRef::Mask(&m.id))).collect()
}

/// What [`set_members`] did (`error`: 'mask' or 'shape').
#[derive(Clone, Debug, PartialEq)]
pub enum Members {
    Changed { added: Vec<u64>, removed: Vec<u64> },
    Error(&'static str),
}

/// `setMembers(doc, maskId, ids, map)`.
pub fn set_members(doc: &mut Doc, mask: &str, ids: &[u64], sp: SpaceId) -> Result<Members, DocError> {
    let Some(m) = as_mask(doc, sp, MaskRef::Mask(mask)) else { return Ok(Members::Error("mask")) };
    let mut want: Vec<u64> = Vec::new();
    for id in ids {
        if doc.get_in(sp, *id).is_some_and(|e| e.typ() != "viewport") {
            push_new(&mut want, *id);
        }
    }
    if m.shapes.iter().any(|s| want.contains(s)) {
        return Ok(Members::Error("shape"));
    }
    let add: Vec<u64> = want.iter().copied().filter(|id| !m.members.contains(id)).collect();
    let drop: Vec<u64> = m.members.iter().copied().filter(|id| !want.contains(id)).collect();
    doc.change("CLIPMASK", |d| {
        for id in &add {
            if let Some(e) = d.get_in(sp, *id).cloned() {
                d.update_in(*id, set_clip(&e, &m.mask, false, false), sp)?;
            }
        }
        for id in &drop {
            if let Some(e) = d.get_in(sp, *id).cloned() {
                d.update_in(*id, drop_clip(&e, &m.mask), sp)?;
            }
        }
        Ok(())
    })?;
    Ok(Members::Changed { added: add, removed: drop })
}

/// `setShowShape(doc, maskId, on, map)` → whether the mask exists.
pub fn set_show_shape(doc: &mut Doc, mask: &str, on: bool, sp: SpaceId) -> Result<bool, DocError> {
    let Some(m) = as_mask(doc, sp, MaskRef::Mask(mask)) else { return Ok(false) };
    doc.change("CLIPMASK", |d| {
        for s in &m.shapes {
            if let Some(e) = d.get_in(sp, *s).cloned() {
                d.update_in(*s, set_clip(&e, &m.mask, true, on), sp)?;
            }
        }
        Ok(())
    })?;
    Ok(true)
}

/// `outermostMasks(doc, ids, map)`: the masks a selection holds that are not inside another one of them (RELEASE takes these).
pub fn outermost_masks(doc: &Doc, ids: &[u64], sp: SpaceId) -> Vec<String> {
    let Some((plan, plan_ids)) = plan_of(doc, sp) else { return Vec::new() };
    let mut found: Vec<&crate::vectorfx::Mask> = Vec::new();
    for id in ids {
        let Some(at) = plan_ids.iter().position(|x| *x == Some(*id)) else { continue };
        for m in plan.chain(at).into_iter().chain(plan.shape_of(at)) {
            if !found.iter().any(|f| f.id == m.id) {
                found.push(m);
            }
        }
    }
    found.iter().filter(|m| m.parent.as_ref().is_none_or(|p| !found.iter().any(|f| f.id == *p))).map(|m| m.id.clone()).collect()
}
