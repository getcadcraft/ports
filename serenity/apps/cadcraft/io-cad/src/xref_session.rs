//! xref-inplace.js (0.17.0), the session of editing a linked drawing in place (REFEDIT on a link) as it stands on the drawing:
//! [`open_link_edit`] places copies of the link's objects in the drawing as the working set (`Doc::ref_edit`), [`follow`] is
//! the pass `Doc.editHooks` runs after each step of the session (the host installs it once with
//! `cc_cad::doc::install_op_hook(cc_io_cad::xref_session::follow)`), [`session_edits_of`] reads the working set back,
//! [`keep_link_edit`] and [`discard_link_edit`] end the session. The pieces that work on data (matching, `file_drawing`,
//! `as_in_file`, `link_layer`, `link_block`) are in [`crate::xref_inplace`].
//!
//! One difference from the JavaScript: it tells an object the session did not touch from one it did by identity (`now ===
//! it.placed`); here an object counts as untouched when it equals the copy that was placed.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::xref_inplace::{Own, SessionEdits, SessionItem, as_in_file, link_block, link_layer, own_state, session_edits};
use cc_cad::doc::{Block, Doc, DocError, EntOp, IdSet, Layer, LayerState, LinkItem, LinkSession, RefEdit};
use cc_cad::entity::{Color, Entity, Geo};
use cc_cad::js;
use cc_cad_geom::geom::{insert_matrix, m_inverse};
use cc_cad_geom::tx::tx_entity;
use serde_json::{Value, json};
use std::collections::HashSet;

/// `ownState(doc, name)`: what the drawing holds that is not the link and not the working set.
pub fn doc_own_state(doc: &Doc, name: &str) -> String {
    let model: Vec<Value> = doc.model().map(Entity::to_value).collect();
    let layouts: Vec<Value> = doc
        .layouts
        .iter()
        .map(|l| json!({ "name": l.name, "paper": Value::Object(l.paper.clone()), "entities": doc.space_entities(l.space).map(Entity::to_value).collect::<Vec<_>>() }))
        .collect();
    let layers: Vec<Value> = doc.layers.values().map(Layer::to_value).collect();
    let blocks: Vec<Value> = doc.blocks.values().map(Block::to_value).collect();
    own_state(&Own { model: &model, layouts: &layouts, layers: &layers, blocks: &blocks }, name, None)
}

/// `openLinkEdit(doc, refId, { wall })`: start the session (after `link_refusal` and `match_file`). One undo step, which Undo
/// does not pass while the session runs (when `wall` is not empty) → the number of objects placed. `None`: no such reference.
pub fn open_link_edit(doc: &mut Doc, ref_id: u64, wall: &str) -> Result<Option<usize>, DocError> {
    let Some(rf) = doc.get(ref_id).cloned() else { return Ok(None) };
    let Geo::Insert(ins) = &rf.geo else { return Ok(None) };
    let name = ins.block.clone();
    let Some(blk) = doc.blocks.get(&name).cloned() else { return Ok(None) };
    let m = insert_matrix(ins, &blk);
    let (mark, map) = (doc.mark(), doc.space);
    let link = LinkSession {
        name: name.clone(),
        items: Vec::new(),
        opening: true,
        was_dirty: doc.dirty(),
        own: doc_own_state(doc, &name),
        current: doc.layer_state().current,
        step: None,
    };
    doc.ref_edit = Some(RefEdit { ref_id, name: name.clone(), map, ids: IdSet::new(), m, mark, attdefs0: Vec::new(), link: Some(link) });
    let placed = doc.change("REFEDIT", |d| {
        let mut items: Vec<LinkItem> = Vec::new();
        for orig in blk.entities.iter() {
            let mut e = orig.clone();
            if e.color.is_none() {
                e.color = Some(Color::Null);
            }
            let added = d.add_in(tx_entity(&e, &m), map)?;
            let id = added.id.unwrap_or(0);
            items.push(LinkItem { id, orig: orig.to_value(), placed: added });
        }
        // the link's layer of the current layer's name, when it has one, is the current layer while the session runs
        let mut s = d.layer_state();
        let want = format!("{name}|{}", s.current);
        if s.list.iter().any(|l| l.name == want) {
            s.current = want;
            d.set_layer_state(&s)?;
        }
        Ok(items)
    });
    let items = match placed {
        Ok(i) => i,
        Err(e) => {
            doc.ref_edit = None;
            return Err(e);
        }
    };
    let n = items.len();
    let top = doc.mark().checked_sub(1).filter(|_| doc.can_undo());
    if let Some(re) = doc.ref_edit.as_mut()
        && let Some(l) = re.link.as_mut()
    {
        l.items = items;
        l.opening = false;
        l.step = top;
    }
    if let Some(at) = top
        && !wall.is_empty()
    {
        doc.set_wall(at, Some(wall.to_string()));
    }
    Ok(Some(n))
}

/// `sessionEdits(doc)`: the working set back in the link's own space.
pub fn session_edits_of(doc: &Doc) -> Option<SessionEdits> {
    let re = doc.ref_edit.as_ref()?;
    let link = re.link.as_ref()?;
    let inv = m_inverse(&re.m)?;
    let items: Vec<SessionItem> = link
        .items
        .iter()
        .map(|it| SessionItem {
            id: it.id.cast_signed(),
            orig: it.orig.clone(),
            now: match doc.get_in(re.map, it.id) {
                None => None,
                Some(now) if *now == it.placed => Some(None),
                Some(now) => Some(Some(now.to_value())),
            },
        })
        .collect();
    let others: Vec<(i64, Option<Value>)> =
        re.ids.iter().map(|id| (id.cast_signed(), doc.get_in(re.map, id).map(Entity::to_value))).collect();
    Some(session_edits(&re.name, &inv, &items, &others))
}

/// `linkLayer(doc, root, layer)` on the drawing: the link's layer of a host layer's name, made with that layer's look when the
/// link has none.
fn link_layer_doc(doc: &mut Doc, root: &str, layer: Option<&str>) -> Result<String, DocError> {
    let mut list: Vec<Value> = doc.layers.values().map(Layer::to_value).collect();
    let before = list.len();
    let want = link_layer(&mut list, root, layer);
    if list.len() > before {
        let mut s = doc.layer_state();
        if let Some(l) = list.last() {
            s.list.push(Layer::from_state_value(l));
        }
        let state = LayerState { list: s.list, current: s.current };
        doc.set_layer_state(&state)?;
    }
    Ok(want)
}

/// `linkBlock(doc, root, block, seen)` on the drawing: a block put into the link (as "Plan|Door").
fn link_block_doc(doc: &mut Doc, root: &str, block: &str, seen: &mut HashSet<String>) -> Result<String, DocError> {
    let mut blocks: Vec<Value> = doc.blocks.values().map(Block::to_value).collect();
    let mut layers: Vec<Value> = doc.layers.values().map(Layer::to_value).collect();
    let (nb, nl) = (blocks.len(), layers.len());
    let want = link_block(&mut blocks, &mut layers, root, block, seen);
    if layers.len() > nl {
        let mut s = doc.layer_state();
        for l in &layers[nl..] {
            s.list.push(Layer::from_state_value(l));
        }
        let state = LayerState { list: s.list, current: s.current };
        doc.set_layer_state(&state)?;
    }
    for b in &blocks[nb..] {
        doc.define_block(&Block::from_value(b))?;
    }
    Ok(want)
}

fn set_block(e: &mut Entity, block: &str) {
    match &mut e.geo {
        Geo::Insert(i) => i.block = block.to_string(),
        Geo::Dim(d) => d.block = Some(block.to_string()),
        _ => {
            e.extra.insert("block".into(), json!(block));
        }
    }
}

/// `follow(doc, ops)`: after each step of the session, names into the link's, then the link's block made again. A pass for
/// `cc_cad::doc::install_op_hook`.
pub fn follow(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    let Some(re) = doc.ref_edit.as_ref() else { return Ok(()) };
    let Some(link) = re.link.as_ref() else { return Ok(()) };
    if link.opening {
        return Ok(());
    }
    let (map, root) = (re.map, re.name.clone());
    let touched: Vec<u64> = ops.iter().filter(|op| op.space == map && re.ids.has(op.id)).map(|op| op.id).collect();
    if touched.is_empty() {
        return Ok(());
    }
    for id in touched {
        let Some(mut e) = doc.get_in(map, id).cloned() else { continue };
        let layer = link_layer_doc(doc, &root, e.layer.as_deref().filter(|l| !l.is_empty()))?;
        let block = match cc_cad::doc::block_ref(&e) {
            Some(b) => Some(link_block_doc(doc, &root, b, &mut HashSet::new())?),
            None => None,
        };
        let block_changed = block.as_deref() != cc_cad::doc::block_ref(&e);
        if e.layer.as_deref() != Some(layer.as_str()) || block_changed {
            e.layer = Some(layer);
            if let (Some(b), true) = (block.as_deref(), block_changed) {
                set_block(&mut e, b);
            }
            doc.update_in(id, e, map)?;
        }
    }
    let Some(edits) = session_edits_of(doc) else { return Ok(()) };
    if let Some(mut b) = doc.blocks.get(&root).cloned() {
        b.entities = edits.entities.iter().map(Entity::from_value).collect();
        doc.define_block(&b)?;
    }
    Ok(())
}

/// `keepLinkEdit(doc, { wall, written })`: the session's end after the file is written: the copies go, the link's block stays
/// edited. The whole session is one step that Undo does not pass (the file is written); the drawing counts as changed only if
/// something of its own changed. `written` is the drawing the file was written from (as `file_drawing` gave it). → the ended
/// session, `None` when there was none.
pub fn keep_link_edit(doc: &mut Doc, wall: &str, written: Option<&Value>) -> Result<Option<RefEdit>, DocError> {
    let Some(re) = doc.ref_edit.clone() else { return Ok(None) };
    let Some(link) = re.link.clone() else { return Ok(None) };
    let Some(edits) = session_edits_of(doc) else { return Ok(None) };
    if let Some(at) = link.step {
        doc.set_wall(at, None);
    }
    doc.ref_edit = None;
    doc.change("REFEDIT", |d| {
        for id in re.ids.iter() {
            if d.get_in(re.map, id).is_some() {
                d.remove_in(id, re.map)?;
            }
        }
        if let Some(mut b) = d.blocks.get(&re.name).cloned() {
            b.entities = edits.entities.iter().map(Entity::from_value).collect();
            d.define_block(&b)?;
        }
        if let Some(w) = written {
            let mut blocks: Vec<Value> = d.blocks.values().map(Block::to_value).collect();
            let before = blocks.clone();
            as_in_file(&mut blocks, &re.name, w);
            for b in &blocks {
                let name = b.get("name").map(js::to_js_string).unwrap_or_default();
                if before.iter().find(|x| x.get("name").map(js::to_js_string).as_deref() == Some(name.as_str())) != Some(b) {
                    d.define_block(&Block::from_value(b))?;
                }
            }
        }
        let mut s = d.layer_state();
        if s.list.iter().any(|l| l.name == link.current) && s.current != link.current {
            s.current = link.current.clone();
            d.set_layer_state(&s)?;
        }
        Ok(())
    })?;
    doc.squash(re.mark, "REFEDIT");
    if doc.can_undo() {
        doc.set_wall(doc.mark().saturating_sub(1), Some(wall.to_string()));
    }
    doc.clear_redo();
    if !link.was_dirty && doc_own_state(doc, &re.name) == link.own {
        doc.mark_saved();
    }
    Ok(Some(re))
}

/// `discardLinkEdit(doc)`: REFCLOSE Discard: the drawing as it was when the session began, the link's block the very same.
pub fn discard_link_edit(doc: &mut Doc) -> Option<RefEdit> {
    let re = doc.ref_edit.clone()?;
    let link = re.link.clone()?;
    if let Some(at) = link.step {
        doc.set_wall(at, None);
    }
    doc.ref_edit = None;
    while doc.mark() > re.mark && doc.undo().is_some() {}
    doc.clear_redo();
    if !link.was_dirty && doc_own_state(doc, &re.name) == link.own {
        doc.mark_saved();
    }
    Some(re)
}
