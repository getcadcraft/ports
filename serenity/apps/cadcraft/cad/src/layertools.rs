//! layertools.js (CadCraft 0.14.0), the parts other modules stand on: an edit of the layer table as one undo step
//! (`changeLayers`), every object of a drawing with a way to change or erase it (`forEachObject`), and LAYMRG's work
//! (`mergeLayers`). The commands themselves are in cc-engine.

use std::collections::HashSet;

use crate::doc::{Block, Doc, DocError, LayerState, MODEL};
use crate::entity::Entity;

/// `changeLayers(doc, label, edit)`: one undo step when `edit` changed a copy of the layer table (and the current
/// layer); nothing changed = no step → (changed, what `edit` gave back).
pub fn change_layers<T>(doc: &mut Doc, label: &str, edit: impl FnOnce(&mut LayerState) -> T) -> Result<(bool, T), DocError> {
    let before = doc.layer_state();
    let mut state = before.clone();
    let r = edit(&mut state);
    if state == before {
        return Ok((false, r));
    }
    doc.change(label, |d| d.set_layer_state(&state))?;
    Ok((true, r))
}

/// `forEachObject(doc, fn)`: every object in the model, on every sheet and in every block; `f` → `Some(Some(next))`
/// changes it, `Some(None)` erases it, `None` leaves it. Inside a change.
pub fn for_each_object(d: &mut Doc, f: &mut dyn FnMut(&Entity) -> Option<Option<Entity>>) -> Result<(), DocError> {
    let mut maps = vec![MODEL];
    maps.extend(d.layouts.iter().map(|l| l.space));
    for s in maps {
        // only the objects `f` touches are copied: a drawing of a million objects is walked, not cloned
        let mut edits: Vec<(u64, Option<Entity>)> = Vec::new();
        for e in d.space_entities(s) {
            if let (Some(id), Some(next)) = (e.id, f(e)) {
                edits.push((id, next));
            }
        }
        for (id, next) in edits {
            match next {
                Some(n) => {
                    d.replace_in(id, n, s)?;
                }
                None => d.remove_in(id, s)?,
            }
        }
    }
    let mut redefined: Vec<Block> = Vec::new();
    for b in d.blocks.values() {
        let mut changed = false;
        let mut ents = Vec::new();
        for e in b.entities.iter() {
            match f(e) {
                Some(Some(next)) => {
                    ents.push(next);
                    changed = true;
                }
                Some(None) => changed = true,
                None => ents.push(e.clone()),
            }
        }
        if changed {
            let mut nb = b.clone();
            nb.entities = ents.into();
            redefined.push(nb);
        }
    }
    for nb in &redefined {
        d.define_block(nb)?;
    }
    Ok(())
}

/// Why `mergeLayers` refuses (the reference answers with the catalog's line; the key is named with each).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeError {
    /// every source is the target itself (`cmd.laymrg.same`)
    Same,
    /// there is no layer with the target's name (`cmd.layer.none`, `{layer}`)
    NoLayer(String),
    /// layer 0 cannot be merged into another (`cmd.laymrg.zero`)
    Zero,
}

/// What `mergeLayers` did: objects moved, layers taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merged {
    pub moved: usize,
    pub layers: usize,
}

/// `mergeLayers(doc, from, to)`: move every object on the `from` layers to `to` (model, sheets, blocks) and remove
/// those layers; one undo step (`LAYMRG`), or part of the change it runs in. The current layer follows.
pub fn merge_layers(doc: &mut Doc, from: &[String], to: &str) -> Result<Result<Merged, MergeError>, DocError> {
    let src: HashSet<&str> = from.iter().map(String::as_str).filter(|n| *n != to).collect();
    if src.is_empty() {
        return Ok(Err(MergeError::Same));
    }
    if !doc.layers.contains_key(to) {
        return Ok(Err(MergeError::NoLayer(to.to_string())));
    }
    if src.contains("0") {
        return Ok(Err(MergeError::Zero));
    }
    let mut moved = 0usize;
    doc.change("LAYMRG", |d| {
        for_each_object(d, &mut |e| {
            if e.layer.as_deref().is_some_and(|l| src.contains(l)) {
                moved = moved.saturating_add(1);
                let mut n = e.clone();
                n.layer = Some(to.to_string());
                Some(Some(n))
            } else {
                None
            }
        })?;
        let mut s = d.layer_state();
        s.list.retain(|l| !src.contains(l.name.as_str()));
        if src.contains(s.current.as_str()) {
            s.current = to.to_string();
        }
        d.set_layer_state(&s)
    })?;
    Ok(Ok(Merged { moved, layers: src.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Doc {
        let mut d = Doc::new();
        d.load(&json!({
            "layers": [{"name": "A", "color": 1}, {"name": "B", "color": 2}, {"name": "C", "color": 3}],
            "entities": [
                {"type": "line", "layer": "A", "x1": 0, "y1": 0, "x2": 1, "y2": 0},
                {"type": "line", "layer": "B", "x1": 0, "y1": 1, "x2": 1, "y2": 1},
                {"type": "line", "layer": "C", "x1": 0, "y1": 2, "x2": 1, "y2": 2}
            ],
            "blocks": [{"name": "K", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "A", "x1": 0, "y1": 0, "x2": 1, "y2": 1}]}],
            "layouts": [{"name": "S", "paper": {"w": 420, "h": 297, "unit": "mm"}, "entities": [{"type": "line", "layer": "B", "x1": 0, "y1": 0, "x2": 5, "y2": 5}]}]
        }));
        d
    }

    /// layertools.js `mergeLayers` read as source: model, sheets and blocks move, the layers go, the current layer
    /// follows, one undo step; the three refusals.
    #[test]
    fn merging_moves_objects_everywhere_and_is_one_undo_step() {
        let mut d = sample();
        d.set_layer("A", &crate::Obj::new(), true).expect("current");
        let depth = d.undo_stack.len();
        let r = merge_layers(&mut d, &["A".to_string(), "B".to_string(), "C".to_string()], "C").expect("a change");
        assert_eq!(r, Ok(Merged { moved: 4, layers: 2 }));
        assert_eq!(d.undo_stack.len(), depth + 1);
        assert!(d.model().all(|e| e.layer.as_deref() == Some("C")));
        assert_eq!(d.blocks.get("K").expect("the block").entities[0].layer.as_deref(), Some("C"));
        let sheet = d.layouts[0].space;
        assert!(d.space_entities(sheet).all(|e| e.layer.as_deref() == Some("C")));
        assert!(!d.layers.contains_key("A") && !d.layers.contains_key("B"));
        assert_eq!(d.current.layer, "C", "the current layer was merged: the target is current");
        d.undo();
        assert!(d.layers.contains_key("A") && d.current.layer == "A");
        assert_eq!(d.model().filter(|e| e.layer.as_deref() == Some("A")).count(), 1);
    }

    #[test]
    fn merging_refuses_itself_a_missing_target_and_layer_zero() {
        let mut d = sample();
        let depth = d.undo_stack.len();
        assert_eq!(merge_layers(&mut d, &["A".to_string()], "A").expect("no change"), Err(MergeError::Same));
        assert_eq!(merge_layers(&mut d, &["A".to_string()], "Nope").expect("no change"), Err(MergeError::NoLayer("Nope".into())));
        assert_eq!(merge_layers(&mut d, &["0".to_string()], "A").expect("no change"), Err(MergeError::Zero));
        assert_eq!(d.undo_stack.len(), depth, "a refusal is not an undo step");
    }

    #[test]
    fn a_layer_edit_that_changes_nothing_is_no_undo_step() {
        let mut d = sample();
        let depth = d.undo_stack.len();
        let (changed, n) = change_layers(&mut d, "T", |s| s.list.len()).expect("no change");
        assert!(!changed);
        assert_eq!(n, 4);
        assert_eq!(d.undo_stack.len(), depth);
        let (changed, ()) = change_layers(&mut d, "T", |s| {
            if let Some(l) = s.list.iter_mut().find(|l| l.name == "B") {
                l.on = false;
            }
        })
        .expect("a change");
        assert!(changed);
        assert_eq!(d.undo_stack.len(), depth + 1);
        assert!(!d.layers.get("B").expect("B").on);
    }
}
