//! apply-pc.js (0.17.0): the Apply step for pads and corridors (0.15 FX.1088). The same draft pattern as `apply_draft`
//! (a pending copy `pend` on the object, shown by the panel, ignored by the model until Apply), for the two objects that
//! are re-worked on every change: a pad's elevation and slopes, a corridor's stations, widths and templates.
//!
//! Each edit is one undo step of the project (`Project::change`). The JavaScript also hands `project.change` a hint of
//! which chunks changed (`keys`) and asks it to re-grade (`settle`); the Rust project has neither, so they are not
//! passed (the result and the undo step are the same). The edit function receives a copy of the state taken before the
//! edit where the JavaScript hands the live state.

use crate::apply_draft as ad;
use crate::project::Project;
use serde_json::Value;

fn list<'a>(state: &'a Value, k: &str) -> &'a [Value] {
    state.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn id_is(x: &Value, id: &str) -> bool {
    x.get("id").and_then(Value::as_str) == Some(id)
}

/// `padOf(state, id)`.
pub fn pad_of<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    list(state, "pads").iter().find(|p| id_is(p, id))
}
/// Where `findCorridor(state, key)` finds a corridor: (alignment index, index in `corridors`, None = the alignment's own).
fn find_corridor(state: &Value, key: &str) -> Option<(usize, Option<usize>)> {
    for (ai, a) in list(state, "alignments").iter().enumerate() {
        if a.get("corridor").is_some_and(|c| crate::js::truthy(Some(c))) && id_is(a, key) {
            return Some((ai, None));
        }
        if let Some(i) = a.get("corridors").and_then(Value::as_array).and_then(|cs| cs.iter().position(|c| id_is(c, key))) {
            return Some((ai, Some(i)));
        }
    }
    None
}
/// `corridorOf(state, key)`: a corridor by its key (the alignment's id for its own corridor, or a `cr<n>` id).
pub fn corridor_of<'a>(state: &'a Value, key: &str) -> Option<&'a Value> {
    let (ai, ci) = find_corridor(state, key)?;
    let a = list(state, "alignments").get(ai)?;
    match ci {
        None => a.get("corridor"),
        Some(i) => a.get("corridors")?.get(i),
    }
}
fn corridor_mut<'a>(state: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    let (ai, ci) = find_corridor(state, key)?;
    let a = state.get_mut("alignments")?.as_array_mut()?.get_mut(ai)?;
    match ci {
        None => a.get_mut("corridor"),
        Some(i) => a.get_mut("corridors")?.as_array_mut()?.get_mut(i),
    }
}
fn pad_mut<'a>(state: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    state.get_mut("pads")?.as_array_mut()?.iter_mut().find(|p| id_is(p, id))
}
/// `aidOf(state, key)`: the id of the alignment a corridor belongs to.
pub fn aid_of(state: &Value, key: &str) -> Option<String> {
    let (ai, _) = find_corridor(state, key)?;
    list(state, "alignments").get(ai)?.get("id").and_then(Value::as_str).map(str::to_string)
}
/// `waitingPads(state)`: the pads with changes waiting.
pub fn waiting_pads(state: &Value) -> Vec<Value> {
    list(state, "pads").iter().filter(|p| ad::has_pend(p)).cloned().collect()
}
/// `waitingCorridors(state)`: the corridors (an alignment's own, then its others) with changes waiting.
pub fn waiting_corridors(state: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for a in list(state, "alignments") {
        if let Some(c) = a.get("corridor").filter(|c| ad::has_pend(c)) {
            out.push(c.clone());
        }
        for c in a.get("corridors").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            if ad::has_pend(c) {
                out.push(c.clone());
            }
        }
    }
    out
}

/// `editPad(project, id, label, fn(workingCopy, state), { auto })`: one undo step; the edit waits as the pad's pending
/// copy unless `auto`. True when the project changed.
pub fn edit_pad(project: &mut Project, id: &str, label: &str, f: &mut dyn FnMut(&mut Value, &Value), auto: bool) -> bool {
    project.change(label, &mut |st| {
        let before = st.clone();
        if let Some(p) = pad_mut(st, id) {
            ad::edit(p, &mut |w| f(w, &before), auto);
        }
    })
}
/// `applyPad(project, ids, label)`: the pending copies become the pads, ONE undo step.
pub fn apply_pad(project: &mut Project, ids: &[&str], label: &str) -> bool {
    project.change(label, &mut |st| {
        for id in ids {
            if let Some(p) = pad_mut(st, id) {
                ad::commit(p);
            }
        }
    })
}
/// `discardPad(project, ids, label)`: the pending copies go, ONE undo step.
pub fn discard_pad(project: &mut Project, ids: &[&str], label: &str) -> bool {
    project.change(label, &mut |st| {
        for id in ids {
            if let Some(p) = pad_mut(st, id) {
                ad::drop_pend(p);
            }
        }
    })
}
/// `editCorridor(project, key, label, fn(workingCopy, state), { auto })`; key = the alignment's id (its own corridor) or a `cr<n>` id.
pub fn edit_corridor(project: &mut Project, key: &str, label: &str, f: &mut dyn FnMut(&mut Value, &Value), auto: bool) -> bool {
    project.change(label, &mut |st| {
        let before = st.clone();
        if let Some(c) = corridor_mut(st, key) {
            ad::edit(c, &mut |w| f(w, &before), auto);
        }
    })
}
/// `applyCorridor(project, keys, label)`.
pub fn apply_corridor(project: &mut Project, keys: &[&str], label: &str) -> bool {
    project.change(label, &mut |st| {
        for k in keys {
            if let Some(c) = corridor_mut(st, k) {
                ad::commit(c);
            }
        }
    })
}
/// `discardCorridor(project, keys, label)`.
pub fn discard_corridor(project: &mut Project, keys: &[&str], label: &str) -> bool {
    project.change(label, &mut |st| {
        for k in keys {
            if let Some(c) = corridor_mut(st, k) {
                ad::drop_pend(c);
            }
        }
    })
}
