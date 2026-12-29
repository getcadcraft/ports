//! objhide.js (CadCraft 0.17.0, ORS.5): hide or isolate picked objects for this session. DOM-free.
//!
//! The state is `Doc::ors_hidden`: a set of object ids (`Doc::load` clears it). It is not part of the drawing: never saved, never an
//! undo step, never marks the drawing as changed. `Doc::visible` says no for a hidden object, so it is not drawn, not picked, not snapped
//! to, not zoomed to and not plotted, and commands that take "all" pass it over. An object drawn after an isolate is not hidden. Layers
//! are untouched.

use std::collections::HashSet;

use crate::doc::Doc;
use crate::doc::{DocEvent, MODEL};

fn bump(doc: &mut Doc) {
    doc.ors_hidden_version = doc.ors_hidden_version.saturating_add(1); // view.js keys its picture on it
    doc.emit(DocEvent::OrsHidden);
}
fn exists(doc: &Doc, id: u64) -> bool {
    doc.get_in(MODEL, id).is_some() || doc.layouts.iter().any(|l| doc.get_in(l.space, id).is_some())
}

/// `hiddenCount(doc)`: hidden objects that still exist (ids of erased objects are dropped on the way).
pub fn hidden_count(doc: &mut Doc) -> usize {
    let Some(h) = doc.ors_hidden.take() else { return 0 };
    if h.is_empty() {
        return 0;
    }
    let keep: HashSet<u64> = h.into_iter().filter(|id| exists(doc, *id)).collect();
    let n = keep.len();
    if n > 0 {
        doc.ors_hidden = Some(keep);
    }
    n
}
/// `hideObjects(doc, ids)`: how many more are hidden now.
pub fn hide_objects(doc: &mut Doc, ids: &[u64]) -> usize {
    let mut h = doc.ors_hidden.take().unwrap_or_default();
    let was = h.len();
    for &id in ids {
        if doc.get(id).is_some() {
            h.insert(id);
        }
    }
    let n = h.len() - was;
    if n > 0 {
        doc.ors_hidden = Some(h);
        bump(doc);
    } else if !h.is_empty() {
        doc.ors_hidden = Some(h);
    }
    n
}
/// `isolateObjects(doc, ids)`: how many were hidden: every other object of the open space that could be seen.
pub fn isolate_objects(doc: &mut Doc, ids: &[u64]) -> usize {
    let keep: HashSet<u64> = ids.iter().copied().filter(|id| doc.get(*id).is_some()).collect();
    if keep.is_empty() {
        return 0;
    }
    let others: Vec<u64> =
        doc.entities().filter(|e| e.typ() != "viewport" && doc.visible(e)).filter_map(|e| e.id).filter(|id| !keep.contains(id)).collect();
    hide_objects(doc, &others)
}
/// `showObjects(doc, ids)`: how many of these came back (selection sets: Show).
pub fn show_objects(doc: &mut Doc, ids: &[u64]) -> usize {
    let Some(h) = doc.ors_hidden.as_mut() else { return 0 };
    let n = ids.iter().filter(|id| h.remove(id)).count();
    if n > 0 {
        if h.is_empty() {
            doc.ors_hidden = None;
        }
        bump(doc);
    }
    n
}
/// `unhideAll(doc)`: how many came back.
pub fn unhide_all(doc: &mut Doc) -> usize {
    let n = hidden_count(doc);
    if doc.ors_hidden.is_some() {
        doc.ors_hidden = None;
        bump(doc);
    }
    n
}
