//! clip-cad.js (CadCraft 0.17.0, VX.6): clipping masks in a drawing: make, release and ask about masks, and keep a set together (a click or a
//! window on any member or shape selects the whole set: an expand hook). The record and the rules are [`crate::vectorfx`]; the shape's
//! outline is [`crate::clip_geom`].
//!
//! What counts as a shape: any closed object (circle, closed polyline with arcs, closed ellipse, closed spline, a hatch: its loops, a loop
//! inside an odd number of the others is a hole). An object in a GROUP stands for the group's outline: the group's hatches when it has any,
//! else its closed objects: the clip is their union. [`shape_set`] says which.
//!
//! Not here: `setEdit` / `editing` (the view's "editing this mask" state, `doc.clipEdit`, with its `clipedit` event: the caller keeps it and
//! clears it when [`release_mask`] frees the mask being edited) and `clipCopyHook` (a copy of a whole mask is a new mask: the Doc's change hook,
//! see the ledger).

use cc_cad::doc::SpaceId;
use cc_cad::entity::Entity;
use cc_cad::groups::{groups_of, list_groups, pick_style};
use cc_cad::{Doc, DocError};

use crate::clip_geom::shape_loops;
use crate::vectorfx::{CLIP_APP, Plan, clips_of, drop_clip, new_mask_id, plan_masks, set_clip};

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
