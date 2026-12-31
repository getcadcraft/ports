//! mledit-cmd.js `mlineCopyHook` (CadCraft 0.17.0): a change that only adds marked multiline objects beside ones that stay (COPY, MIRROR,
//! ARRAY, paste) made copies: each full set gets a mark of its own, so the copy is a multiline of its own. A change that also removes or
//! alters an object of that mark (BREAK, TRIM, MLEDIT) keeps the mark on every piece. Runs once per `Doc::change` through the op hook
//! ([`cc_cad::doc::install_op_hook`]); [`install_hooks`] turns it on. The command's prompts (MLEDIT itself) are the engine's.
//!
//! `newMarkId` is `'ml' + Math.random().toString(36).slice(2, 12)`: the ten base-36 digits of the fraction, here by repeated multiplication.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::HashSet;

use cc_cad::doc::{EntOp, MODEL, SpaceId};
use cc_cad::entity::Entity;
use cc_cad::{Doc, DocError};

use crate::clip_cad::random_unit;
use crate::mline_edit::{APP, Mark, marks_of, with_marks};

/// `newMarkId()` from one random number in [0, 1): `'ml' + r.toString(36).slice(2, 12)`. The fraction digits are V8's (shortest that reads
/// back as the same number, rounded the way `DoubleToRadixCString` does).
pub fn mark_id_from(r: f64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let value = if r.is_finite() && r > 0.0 && r < 1.0 { r } else { 0.0 };
    let mut fraction = value;
    let mut delta = (0.5 * (f64::from_bits(value.to_bits().saturating_add(1)) - value)).max(f64::from_bits(1));
    let mut digits: Vec<usize> = Vec::new();
    if fraction >= delta {
        loop {
            fraction *= 36.0;
            delta *= 36.0;
            let digit = fraction.floor();
            digits.push(digit as usize);
            fraction -= digit;
            if (fraction > 0.5 || (fraction == 0.5 && digit as usize & 1 == 1)) && fraction + delta > 1.0 {
                // round up, carrying; a carry out of the first digit would reach the integer part (not for a value below 1)
                loop {
                    match digits.pop() {
                        None => break,
                        Some(d) if d + 1 < 36 => {
                            digits.push(d + 1);
                            break;
                        }
                        Some(_) => {}
                    }
                }
                break;
            }
            if fraction < delta {
                break;
            }
        }
    }
    let mut s = String::from("ml");
    s.extend(digits.iter().take(10).map(|d| D.get(*d).map_or('0', |b| char::from(*b))));
    s
}

fn has_mark(e: &Entity) -> bool {
    e.extra.get("xd").and_then(|x| x.get(APP)).is_some_and(|v| cc_cad::js::truthy(Some(v)))
}

/// `mlineCopyHook(doc, ops)`
pub fn mline_copy_hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    // space -> mark id -> [object], in order of first sight
    type ById = Vec<(String, Vec<Entity>)>;
    let mut added: Vec<(SpaceId, ById)> = Vec::new();
    let mut altered: HashSet<String> = HashSet::new();
    for (n, op) in ops.iter().enumerate() {
        if let Some(before) = &op.before {
            if has_mark(before) {
                altered.extend(marks_of(before).into_iter().map(|m| m.id));
            }
            continue;
        }
        let Some(after) = &op.after else { continue };
        // `op.map.get(op.id) === op.after`: a later operation of the change on the same id replaced or removed the object
        let replaced = ops.iter().skip(n + 1).any(|o| o.space == op.space && o.id == op.id);
        if !has_mark(after) || replaced || doc.get_in(op.space, op.id) != Some(after) {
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
        for m in marks_of(after) {
            match by.iter_mut().find(|(k, _)| *k == m.id) {
                Some((_, v)) => v.push(after.clone()),
                None => by.push((m.id, vec![after.clone()])),
            }
        }
    }
    for (space, by) in added {
        if !(space == MODEL || doc.layouts.iter().any(|l| l.space == space)) {
            continue;
        }
        let mut have: Vec<(String, usize)> = Vec::new();
        for e in doc.space_entities(space).filter(|e| has_mark(e)) {
            for m in marks_of(e) {
                if !by.iter().any(|(k, _)| *k == m.id) {
                    continue;
                }
                match have.iter_mut().find(|(k, _)| *k == m.id) {
                    Some((_, c)) => *c += 1,
                    None => have.push((m.id, 1)),
                }
            }
        }
        for (id, ents) in by {
            let had = have.iter().find(|(k, _)| *k == id).map_or(0, |(_, c)| *c);
            let before = had.saturating_sub(ents.len());
            if altered.contains(&id) || before < 1 {
                continue;
            }
            let size = if ents.len() % before == 0 { before } else { ents.len() };
            for chunk in ents.chunks(size) {
                let fresh = mark_id_from(random_unit());
                for e in chunk {
                    let Some(eid) = e.id else { continue };
                    let Some(cur) = doc.get_in(space, eid).cloned() else { continue };
                    let marks: Vec<Mark> =
                        marks_of(&cur).into_iter().map(|m| if m.id == id { Mark { id: fresh.clone(), ..m } } else { m }).collect();
                    doc.update_in(eid, with_marks(&cur, &marks), space)?;
                }
            }
        }
    }
    Ok(())
}

/// What mledit-cmd.js does when it loads: `Doc.editHooks.add(mlineCopyHook)`.
pub fn install_hooks() {
    cc_cad::doc::install_op_hook(mline_copy_hook);
}
