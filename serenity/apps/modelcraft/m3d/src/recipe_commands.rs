//! recipe-commands.js (0.16 MW.1095) — Mirror, Array, Array around an axis and Cut as one-step commands that make a
//! component kept by its recipe, and Back to the original. The stack itself is `group_mods`'s (`def.mods = {src, ops}`).
//! A group's origin is the lowest corner of what was grouped (`Model::make_group`): the mirror plane and the ring's
//! centre start there. `make_recipe` and `back_to_original` go inside ONE `Model::change`.

use serde_json::{Value, json};

use crate::error::{Error, Res};
use crate::group_mods::{can_modify, clean_group_ops, modifier_def, set_modifiers};
use crate::mesh_modifiers::new_mod;
use crate::model::Model;
use crate::model_extra::is_stacked;
use crate::ops::Sel;

pub const RECIPES: [&str; 4] = ["mirror", "array", "radial", "cut"];

fn bad(key: &str) -> Error {
    Error::Msg(crate::i18n::t(key, &[]))
}

/// Merge `extra`'s keys into the item's `params`.
fn with_params(item: &mut Value, extra: Value) {
    if let (Some(p), Some(e)) = (item.get_mut("params").and_then(Value::as_object_mut), extra.as_object()) {
        for (k, v) in e {
            p.insert(k.clone(), v.clone());
        }
    }
}

/// `recipeStart(kind)`: the first item of the stack, cleaned by `cleanGroupOps` (None for an unknown kind).
pub fn recipe_start(kind: &str) -> Option<Value> {
    let (ty, extra) = match kind {
        "mirror" => ("mirror", json!({"x": true, "y": false, "z": false})),
        "array" => ("array", json!({"mode": "linear", "count": 3, "rel": [1, 0, 0], "abs": [0, 0, 0]})),
        "radial" => ("array", json!({"mode": "radial", "count": 6, "axis": "z", "angle": 360, "fill": true, "center": [0, 0, 0]})),
        "cut" => ("boolean", json!({"op": "difference", "target": ""})),
        _ => return None,
    };
    let mut item = new_mod(ty)?;
    with_params(&mut item, extra);
    clean_group_ops(&json!([item])).into_iter().next()
}

/// `canRecipe({selected, dyn})` → Ok, or the words for the status line.
pub fn can_recipe(selected: f64, dyn_: bool) -> Result<(), String> {
    if !(selected > 0.0) {
        return Err(crate::i18n::t("app.group.none", &[]));
    }
    if dyn_ {
        return Err(crate::i18n::t("m3d.model.mods_source_only", &[]));
    }
    Ok(())
}

/// `stackedAt(model, parent, sel)`: the placement id when the selection is exactly one placement, in `parent`, of a
/// component that has a stack; else None.
pub fn stacked_at(model: &Model, parent: &str, sel: &[Sel]) -> Option<f64> {
    let one = match sel {
        [s] if s.t == "i" => s,
        _ => return None,
    };
    let inst = model.defs.get(parent)?.insts.get(one.id)?;
    let d = model.def(&inst.def)?;
    is_stacked(d).then_some(one.id)
}

/// How `make_recipe` made its component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// a group was made of the selection
    Wrapped,
    /// one group or component got its first item
    Started,
    /// a stacked component took the item under what it has
    Added,
}
/// `{iid, def, how}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub iid: f64,
    pub def: String,
    pub how: How,
}

/// `makeRecipe(model, parent, sel, kind)`: call inside ONE `Model::change`.
pub fn make_recipe(model: &mut Model, parent: &str, sel: &[Sel], kind: &str) -> Res<Recipe> {
    let item = recipe_start(kind).ok_or_else(|| bad("app.gmod.bad_stack"))?;
    let picked: Vec<Sel> = sel.iter().filter(|s| s.t == "e" || s.t == "f" || s.t == "i").cloned().collect();
    let one = match picked.as_slice() {
        [s] if s.t == "i" => Some(s.clone()),
        _ => None,
    };
    let inst_def: Option<String> = one.as_ref().and_then(|o| model.defs.get(parent)?.insts.get(o.id)).map(|i| i.def.clone());
    let d_id: Option<String> = inst_def.as_ref().and_then(|d| model.def(d)).map(|d| d.id.clone());
    let has_dyn = d_id.as_ref().and_then(|d| model.def(d)).is_some_and(|d| d.dyn_.is_some());
    can_recipe(picked.len() as f64, has_dyn).map_err(Error::Msg)?;
    if let (Some(o), Some(did)) = (&one, &d_id) {
        if model.def(did).is_some_and(is_stacked) {
            let mut ops: Vec<Value> = model.def(did).and_then(|d| d.mods.as_ref()).map(|m| m.ops.clone()).unwrap_or_default();
            ops.push(item);
            set_modifiers(model, did, &Value::Array(ops))?;
            return Ok(Recipe { iid: o.id, def: did.clone(), how: How::Added });
        }
        if can_modify(model.def(did)) {
            let out = modifier_def(model, did, &json!([item]))?;
            let inst = model.defs.get_mut(parent).and_then(|p| p.insts.get_mut(o.id)).ok_or(Error::Type)?;
            inst.def = out.clone();
            return Ok(Recipe { iid: o.id, def: out, how: How::Started });
        }
    }
    let iid = model.make_group(parent, &picked, "group", None)?;
    let iid = match iid {
        Some(i) if i != 0.0 => i,
        _ => return Err(bad("app.group.none")),
    };
    let src = model.defs.get(parent).and_then(|p| p.insts.get(iid)).map(|g| g.def.clone()).ok_or(Error::Type)?;
    let out = modifier_def(model, &src, &json!([item]))?;
    let g = model.defs.get_mut(parent).and_then(|p| p.insts.get_mut(iid)).ok_or(Error::Type)?;
    g.def = out.clone();
    Ok(Recipe { iid, def: out, how: How::Wrapped })
}

/// `backToOriginal(model, parent, iid)` → (iid, source definition id, how many other placements still use the recipe).
pub fn back_to_original(model: &mut Model, parent: &str, iid: f64) -> Res<(f64, String, f64)> {
    let inst_def = model.defs.get(parent).and_then(|p| p.insts.get(iid)).map(|i| i.def.clone());
    let d = inst_def
        .as_ref()
        .and_then(|d| model.def(d))
        .filter(|d| is_stacked(d))
        .map(|d| (d.id.clone(), d.mods.as_ref().map(|m| m.src.clone()).unwrap_or_default()));
    let Some((did, src_id)) = d else { return Err(bad("app.recipe.not_stacked")) };
    if model.def(&src_id).is_none() {
        return Err(bad("app.gmod.bool.src_gone"));
    }
    let used = model.instance_counts().get(&did).copied().unwrap_or(0.0);
    let others = crate::js::max(0.0, used - 1.0);
    let inst = model.defs.get_mut(parent).and_then(|p| p.insts.get_mut(iid)).ok_or(Error::Type)?;
    inst.def = src_id.clone();
    if !crate::js::truthy(model.instance_counts().get(&did).copied().unwrap_or(0.0)) {
        model.defs.delete(&did);
    }
    Ok((iid, src_id, others))
}
