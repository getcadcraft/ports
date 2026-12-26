//! game-set-names.js (0.14 MW.149) — how a game engine set is known: by the names of the placements that stand side
//! by side. `X_LOD0` is the object; beside it `X_LOD1`… are its levels of detail and `UCX_X_01`… / `UBX_X_01` its
//! collision shapes.

use crate::def::{Def, Inst};
use crate::model::Model;
use regex::Regex;
use std::collections::HashSet;

/// `nameOfPlacement(model, inst)`: the placement's own name, else its definition's.
pub fn name_of_placement(model: &Model, inst: &Inst) -> String {
    match inst.name.as_deref() {
        Some(n) if !n.is_empty() => n.to_string(),
        _ => model.defs.get(&inst.def).map(|d| d.name.clone()).unwrap_or_default(),
    }
}

/// Is `name` a level of detail or a collision shape of the set with this base name?
pub fn is_part_of(name: &str, base: &str) -> bool {
    let e = regex::escape(base);
    Regex::new(&format!(r"^(?:{e}_LOD[1-9]\d?|U(?:CX|BX)_{e}_\d{{2,3}})$")).is_ok_and(|r| r.is_match(name))
}

/// The placements of `def` that are levels or collision shapes of an object standing beside them.
pub fn set_members(model: &Model, def: &Def) -> Vec<f64> {
    let mut out = Vec::new();
    if def.insts.is_empty() {
        return out;
    }
    let names: Vec<(f64, String)> = def.insts.iter().map(|(id, i)| (id, name_of_placement(model, i))).collect();
    let units = |s: &str| s.encode_utf16().count();
    let bases: HashSet<String> =
        names.iter().filter(|(_, n)| units(n) > 5 && n.ends_with("_LOD0")).map(|(_, n)| n[..n.len() - 5].to_string()).collect();
    if bases.is_empty() {
        return out;
    }
    let (ucx, lod) = (Regex::new(r"^U(?:CX|BX)_(.+)_\d{2,3}$"), Regex::new(r"^(.+)_LOD[1-9]\d?$"));
    let (Ok(ucx), Ok(lod)) = (ucx, lod) else { return out };
    for (id, n) in &names {
        let m = ucx.captures(n).or_else(|| lod.captures(n));
        if m.is_some_and(|c| bases.contains(&c[1])) {
            out.push(*id);
        }
    }
    out
}

/// `hasGameSet(model)`.
pub fn has_game_set(model: &Model) -> bool {
    model.defs.values().any(|d| !set_members(model, d).is_empty())
}

/// Does a writer leave out this member of a set? `write` true: written, also on a hidden tag; false: left out;
/// None: as the model shows it (`off` = the hidden tag names).
pub fn leave_out_member(inst: &Inst, write: Option<bool>, off: &HashSet<String>) -> bool {
    write == Some(false) || (write.is_none() && inst.tag.as_deref().is_some_and(|t| !t.is_empty() && off.contains(t)))
}
