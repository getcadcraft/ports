//! fx-cad.js (CadCraft 0.17.0, VX.6): what the view and the pointer ask about blend modes and clipping masks.
//!
//! [`doc_uses_fx`] does any object, block or layer of the drawing use a blend mode or a clipping mask; [`mask_plan`] the plan of
//! one space; [`selection_clips`] the selected objects that are members of a mask apart from the rest; [`masked_out`] is a point
//! on an object of a mask outside its clip, or on a mask's hidden shape. The JavaScript caches per document version; here every
//! call works it out again. Objects are indices into the list of the space (the JavaScript compares objects by identity), and
//! `clipEdit` (the mask being edited, a view setting) is the `clip_edit` argument.

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad::js;

use crate::clip_geom::clip_loops_of;
use crate::vectorfx::{BLEND_APP, CLIP_APP, Plan, plan_masks, point_in_loops};

fn xd_has(e: &Entity, app: &str) -> bool {
    e.get("xd").and_then(|x| x.get(app)).is_some_and(|v| js::truthy(Some(v)))
}
fn uses<'a>(mut it: impl Iterator<Item = &'a Entity>) -> bool {
    it.any(|e| e.get("xd").is_some_and(|x| js::truthy(Some(x))) && (xd_has(e, BLEND_APP) || xd_has(e, CLIP_APP)))
}
/// `docUsesFx(doc)`.
pub fn doc_uses_fx(doc: &Doc) -> bool {
    if doc.layers.values().any(|l| js::truthy(l.extra.get("bm"))) {
        return true;
    }
    if uses(doc.model()) {
        return true;
    }
    if doc.layouts.iter().any(|l| uses(doc.space_entities(l.space))) {
        return true;
    }
    doc.blocks.values().any(|b| uses(b.entities.iter()))
}
/// `maskPlan(doc, map)`: the plan of one space's objects, None when none is in a mask.
pub fn mask_plan(list: &[&Entity]) -> Option<Plan> {
    plan_masks(list)
}
/// `maskedOut(doc, map, e, p)`: is the point on object `e` (an index into `list`) outside the clip of a mask it is in, or on a
/// mask's hidden shape (so a click or a snap there misses it)?
pub fn masked_out(list: &[&Entity], clip_edit: Option<&str>, e: usize, x: f64, y: f64) -> bool {
    let Some(ent) = list.get(e) else { return false };
    if !xd_has(ent, CLIP_APP) {
        return false;
    }
    let Some(plan) = mask_plan(list) else { return false };
    for m in plan.shape_of(e) {
        if !m.show && clip_edit != Some(m.id.as_str()) {
            return true; // a hidden shape cannot be clicked
        }
    }
    for m in plan.chain(e) {
        if clip_edit == Some(m.id.as_str()) {
            continue; // edit contents: everything of the mask can be reached
        }
        let shapes: Vec<&Entity> = m.shapes.iter().filter_map(|i| list.get(*i).copied()).collect();
        let loops = clip_loops_of(&shapes);
        if !loops.is_empty() && !point_in_loops(&loops, x, y) {
            return true;
        }
    }
    false
}
/// The members of one chain of masks.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipGroup {
    pub key: String,
    /// the rings of each mask, outer first
    pub masks: Vec<Vec<Vec<f64>>>,
    pub ents: Vec<usize>,
}
/// `selectionClips(doc, ents, map)`: split objects (indices into `list`) into the ones outlined as they are and the members of
/// masks, grouped by the masks they are in.
pub fn selection_clips(list: &[&Entity], clip_edit: Option<&str>, ents: &[usize]) -> (Vec<usize>, Vec<ClipGroup>) {
    let any = ents.iter().any(|i| list.get(*i).is_some_and(|e| xd_has(e, CLIP_APP)));
    let plan = if any { mask_plan(list) } else { None };
    let Some(plan) = plan else { return (ents.to_vec(), Vec::new()) };
    let mut plain = Vec::new();
    let mut groups: Vec<ClipGroup> = Vec::new();
    for &i in ents {
        let has = list.get(i).is_some_and(|e| xd_has(e, CLIP_APP));
        let chain: Vec<_> = if has { plan.chain(i).into_iter().filter(|m| clip_edit != Some(m.id.as_str())).collect() } else { Vec::new() };
        if chain.is_empty() {
            plain.push(i);
            continue;
        }
        let key = chain.iter().map(|m| m.id.as_str()).collect::<Vec<_>>().join("+");
        match groups.iter_mut().find(|g| g.key == key) {
            Some(g) => g.ents.push(i),
            None => {
                let masks = chain
                    .iter()
                    .map(|m| {
                        let shapes: Vec<&Entity> = m.shapes.iter().filter_map(|s| list.get(*s).copied()).collect();
                        clip_loops_of(&shapes)
                    })
                    .filter(|l| !l.is_empty())
                    .collect();
                groups.push(ClipGroup { key, masks, ents: vec![i] });
            }
        }
    }
    (plain, groups)
}
