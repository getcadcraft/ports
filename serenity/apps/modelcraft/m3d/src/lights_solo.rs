//! lights-solo-mc.js (0.13 ORS4.44) — solo one lamp and duplicate a lamp: pure functions over the model's lamp map.

use crate::model::Light;
use crate::omap::IdMap;
use std::collections::HashMap;

/// The on-states before a solo: lamp id → on.
pub type Was = HashMap<u64, bool>;

/// What `soloPlan` gives: the `on` patches to apply in one undo step and the states to remember.
#[derive(Clone, Debug, PartialEq)]
pub struct SoloPlan {
    pub patches: Vec<(f64, bool)>,
    pub was: Option<Was>,
}

/// `isSolo(lights, id)`: `id` is on and every other lamp is off (and there is more than one lamp).
pub fn is_solo(lights: &IdMap<Light>, id: f64) -> bool {
    if !lights.has(id) || lights.len() < 2 {
        return false;
    }
    lights.iter().all(|(k, l)| (k == id) == l.on)
}

/// `soloPlan(lights, id, was)`: not solo yet: only `id` on, `was` = the states before; already solo: every lamp back
/// to `was` (a lamp with no record stays as it is).
pub fn solo_plan(lights: &IdMap<Light>, id: f64, was: Option<&Was>) -> SoloPlan {
    if !lights.has(id) {
        return SoloPlan { patches: vec![], was: None };
    }
    if is_solo(lights, id) {
        let patches =
            lights.iter().filter_map(|(k, l)| was.and_then(|w| w.get(&k.to_bits())).filter(|w| **w != l.on).map(|w| (k, *w))).collect();
        return SoloPlan { patches, was: None };
    }
    let prev: Was = lights.iter().map(|(k, l)| (k.to_bits(), l.on)).collect();
    let patches = lights.iter().filter(|(k, l)| (*k == id) != l.on).map(|(k, _)| (k, k == id)).collect();
    SoloPlan { patches, was: Some(prev) }
}

/// `duplicateLight(L, step)`: a copy moved by `step` metres along X, named "<name> copy" when it has a name.
pub fn duplicate_light(l: &Light, step: f64) -> Light {
    let mut c = l.clone();
    c.p = [l.p[0] + step, l.p[1], l.p[2]];
    c.name = if l.name.is_empty() { String::new() } else { format!("{} copy", l.name) };
    c
}
