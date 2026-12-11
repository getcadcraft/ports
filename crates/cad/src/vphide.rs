//! vphide.js (CadCraft 0.14.0, MW.306): hide picked objects in ONE sheet viewport. The model and every other viewport
//! still show them. VPHIDE / VPSHOW (`vphide-cmd.js`, `cc-engine/src/cmd/vphide.rs`) are thin over this file.
//!
//! The list is kept on the viewport as `vp.hid = [object key, …]`: the stable key of [`crate::filekeys`], so the list
//! finds its objects again by key and never by session id. It is an ordinary field of the viewport, so undo, redo and
//! a copy of the viewport carry it. cc-cad-geom's walk skips those objects when it draws the model as that viewport
//! shows it (`frozen_set(vp).hid`).
//!
//! Ported function for function: [`clean_hid`] (untrusted input → a clean list or none), [`hidden_of`],
//! [`hidden_count`], [`hidden_set`], [`hidden_ids`], [`hide_objects`] and [`show_objects`].
//!
//! Two things are this tree's own, both in [`hide_objects`]:
//! - The reference gives an object with no key a random one. Here the caller supplies new keys (`mint`), and one that
//!   is not a key, or that an object of the model or this list already has, is asked for again ([`MINT_TRIES`] times at
//!   most, then the object is left as it is): the keys of a repeatable source must not meet.
//! - An id given twice gets one key. (The reference makes two, and leaves the first in the list with no object.)

use std::collections::HashSet;
use std::string::String;
use std::vec::Vec;

use serde_json::Value;

use crate::doc::{Doc, DocError, MODEL, SpaceId};
use crate::entity::Entity;
use crate::filekeys::valid_key;

/// The most keys one viewport's list holds.
pub const MAX_HID: usize = 20_000;
/// How often [`hide_objects`] asks for another key when the one it got cannot be used.
pub const MINT_TRIES: usize = 16;

/// Where a viewport keeps its list (`vp.hid`) and an object its key (`e.key`).
pub const HID_KEY: &str = "hid";
pub const KEY_KEY: &str = "key";

/// `cleanHid(v)`: the valid keys of a list, each once, in order, [`MAX_HID`] at most; None when `v` is not a list or
/// nothing is left.
pub fn clean_hid(v: Option<&Value>) -> Option<Vec<String>> {
    let list = v?.as_array()?;
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for k in list {
        let Some(k) = k.as_str().filter(|k| valid_key(k)) else { continue };
        if !seen.insert(k) {
            continue;
        }
        out.push(k.to_string());
        if out.len() >= MAX_HID {
            break;
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

/// `hiddenOf(vp)`: the keys the viewport hides (none: an empty list).
pub fn hidden_of(vp: &Entity) -> Vec<String> {
    clean_hid(vp.extra.get(HID_KEY)).unwrap_or_default()
}

/// `hiddenCount(vp)`.
pub fn hidden_count(vp: &Entity) -> usize {
    hidden_of(vp).len()
}

/// `hiddenSet(vp)`: the keys as a set, None when the viewport hides nothing.
pub fn hidden_set(vp: &Entity) -> Option<HashSet<String>> {
    let l = hidden_of(vp);
    if l.is_empty() { None } else { Some(l.into_iter().collect()) }
}

/// An object's key (`e.key`), when it has one that is text.
fn key_of(e: &Entity) -> Option<&str> {
    e.extra.get(KEY_KEY).and_then(Value::as_str).filter(|k| !k.is_empty())
}

/// `hiddenIds(doc, vp)`: the model objects (ids) this viewport hides now, in the model's order.
pub fn hidden_ids(doc: &Doc, vp: &Entity) -> Vec<u64> {
    let Some(s) = hidden_set(vp) else { return Vec::new() };
    doc.model().filter(|e| key_of(e).is_some_and(|k| s.contains(k))).filter_map(|e| e.id).collect()
}

/// What [`hide_objects`] did: `hidden` newly hidden, `total` hidden now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hidden {
    pub hidden: usize,
    pub total: usize,
}

/// What [`show_objects`] did: `shown` brought back, `total` still hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub shown: usize,
    pub total: usize,
}

/// The viewport `id` of `space`, as the drawing has it now.
fn viewport(doc: &Doc, space: SpaceId, id: u64) -> Option<Entity> {
    doc.space_map(space).and_then(|m| m.get(&id)).filter(|e| e.typ() == "viewport").cloned()
}

/// `hideObjects(doc, vp, ids, { map, label })`: hide the model objects `ids` in the viewport `vp` of `space`. An
/// object with no key gets one from `mint`, in the same undo step. An id that is no model object, and a viewport, are
/// passed over. None when `vp` is not a viewport of that space; nothing new to hide changes nothing and makes no undo
/// step.
pub fn hide_objects(
    doc: &mut Doc,
    space: SpaceId,
    vp: u64,
    ids: &[u64],
    label: &str,
    mint: &mut dyn FnMut() -> String,
) -> Result<Option<Hidden>, DocError> {
    let Some(e) = viewport(doc, space, vp) else { return Ok(None) };
    let was = hidden_of(&e);
    let mut have: HashSet<String> = was.iter().cloned().collect();
    let mut keys: Vec<String> = Vec::new();
    let mut fresh: Vec<(u64, String)> = Vec::new();
    // the keys the model's objects have (read once, and only when a key has to be made)
    let mut taken: Option<HashSet<String>> = None;
    for id in ids {
        let Some(o) = doc.space_map(MODEL).and_then(|m| m.get(id)) else { continue };
        if o.typ() == "viewport" {
            continue;
        }
        let k = match key_of(o).filter(|k| valid_key(k)) {
            Some(k) => k.to_string(),
            None => match fresh.iter().find(|(i, _)| i == id) {
                Some((_, k)) => k.clone(),
                None => {
                    let used = taken.get_or_insert_with(|| doc.model().filter_map(key_of).map(str::to_string).collect());
                    let mut made = None;
                    for _ in 0..MINT_TRIES {
                        let k = mint();
                        if valid_key(&k) && !used.contains(&k) && !have.contains(&k) {
                            made = Some(k);
                            break;
                        }
                    }
                    let Some(k) = made else { continue };
                    used.insert(k.clone());
                    fresh.push((*id, k.clone()));
                    k
                }
            },
        };
        if have.insert(k.clone()) {
            keys.push(k);
        }
    }
    if keys.is_empty() {
        return Ok(Some(Hidden { hidden: 0, total: was.len() }));
    }
    let hidden = keys.len();
    let mut list = was;
    list.append(&mut keys);
    let list = clean_hid(Some(&Value::Array(list.into_iter().map(Value::String).collect())));
    doc.change(label, |d| {
        for (id, k) in fresh {
            let Some(mut o) = d.space_map(MODEL).and_then(|m| m.get(&id)).cloned() else { continue };
            o.extra.insert(KEY_KEY.into(), Value::String(k));
            d.replace_in(id, o, MODEL)?;
        }
        let mut next = e;
        match list {
            Some(l) => next.extra.insert(HID_KEY.into(), Value::Array(l.into_iter().map(Value::String).collect())),
            None => next.extra.remove(HID_KEY),
        };
        d.replace_in(vp, next, space)?;
        Ok(())
    })?;
    Ok(Some(Hidden { hidden, total: have.len() }))
}

/// `showObjects(doc, vp, ids | null, { map, label })`: show them again — the model objects `ids`, or every hidden one
/// (`ids` None). The list goes from the viewport when nothing is left in it. None when `vp` is not a viewport of
/// that space; nothing to bring back changes nothing and makes no undo step.
pub fn show_objects(doc: &mut Doc, space: SpaceId, vp: u64, ids: Option<&[u64]>, label: &str) -> Result<Option<Shown>, DocError> {
    let Some(e) = viewport(doc, space, vp) else { return Ok(None) };
    let was = hidden_of(&e);
    if was.is_empty() {
        return Ok(Some(Shown { shown: 0, total: 0 }));
    }
    let left: Vec<String> = match ids {
        None => Vec::new(),
        Some(ids) => {
            let model = doc.space_map(MODEL);
            let drop: HashSet<&str> = ids.iter().filter_map(|id| model.and_then(|m| m.get(id)).and_then(key_of)).collect();
            was.iter().filter(|k| !drop.contains(k.as_str())).cloned().collect()
        }
    };
    if left.len() == was.len() {
        return Ok(Some(Shown { shown: 0, total: was.len() }));
    }
    let shown = was.len().saturating_sub(left.len());
    let total = left.len();
    let mut next = e;
    if left.is_empty() {
        next.extra.remove(HID_KEY);
    } else {
        next.extra.insert(HID_KEY.into(), Value::Array(left.into_iter().map(Value::String).collect()));
    }
    doc.change(label, |d| d.replace_in(vp, next, space).map(|_| ()))?;
    Ok(Some(Shown { shown, total }))
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    //! The cases of the reference's `tests/tools/cadcraft-test/vphide.mjs` that are about this module (hide and show,
    //! undo, a key given in the same step, a copy of a viewport, untrusted lists), with its expected values. Its
    //! objects have keys from the start (`doc.stableKeys`); here they get them when they are first hidden, which is
    //! that file's own "an object with no key gets one" case.
    use super::*;
    use crate::doc::Layout;
    use crate::entity::Obj;
    use serde_json::json;

    fn line(y: f64) -> Entity {
        Entity::from_value(&json!({"type": "line", "layer": "0", "x1": 0, "y1": y, "x2": 10, "y2": y, "color": null}))
    }
    fn vp_at(x: f64) -> Entity {
        Entity::from_value(&json!({"type": "viewport", "x": x, "y": 150, "w": 150, "h": 150, "cx": 5, "cy": 2, "s": 5}))
    }
    fn paper() -> Obj {
        json!({"w": 420, "h": 297, "unit": "mm", "x0": 0, "y0": 0}).as_object().cloned().unwrap_or_default()
    }
    /// A source of keys that never repeats: k0, k1, …
    fn counter() -> impl FnMut() -> String {
        let mut n = 0u32;
        move || {
            let k = format!("k{n}");
            n = n.saturating_add(1);
            k
        }
    }
    /// Four lines in the model and two viewports A and B on one sheet → (doc, sheet, line ids, A, B).
    fn seeded() -> (Doc, SpaceId, Vec<u64>, u64, u64) {
        let mut d = Doc::new();
        let (ids, sheet) = d
            .change("seed", |d| {
                let mut ids = Vec::new();
                for y in [0.0, 1.0, 2.0, 3.0] {
                    ids.push(d.add_id(line(y))?);
                }
                let space = d.new_space();
                d.set_layouts(vec![Layout { name: "A-101".into(), paper: paper(), space }])?;
                Ok((ids, space))
            })
            .expect("seed");
        let (a, b) = d.change("vps", |d| Ok((d.add_in_id(vp_at(100.0), sheet)?, d.add_in_id(vp_at(300.0), sheet)?))).expect("vps");
        (d, sheet, ids, a, b)
    }
    fn vp(d: &Doc, sheet: SpaceId, id: u64) -> Entity {
        d.space_map(sheet).and_then(|m| m.get(&id)).cloned().expect("the viewport")
    }

    #[test]
    fn hide_and_show_are_one_undo_step_each() {
        let (mut d, sheet, ids, a, b) = seeded();
        let mut mint = counter();
        let u0 = d.undo_stack.len();
        let r1 = hide_objects(&mut d, sheet, a, &[ids[0], ids[2]], "Hide in viewport", &mut mint).expect("ok");
        assert_eq!(r1, Some(Hidden { hidden: 2, total: 2 }));
        assert_eq!(d.undo_stack.len(), u0 + 1, "two objects hidden in viewport A: one undo step");
        assert_eq!((hidden_count(&vp(&d, sheet, a)), hidden_count(&vp(&d, sheet, b))), (2, 0), "the list is on A only");
        assert_eq!(hidden_ids(&d, &vp(&d, sheet, a)), vec![ids[0], ids[2]], "the list resolves back to those two objects");
        assert_eq!(d.model().count(), 4, "the model still holds every object");
        let r1b = hide_objects(&mut d, sheet, a, &[ids[0]], "Hide in viewport", &mut mint).expect("ok");
        assert_eq!((r1b, d.undo_stack.len()), (Some(Hidden { hidden: 0, total: 2 }), u0 + 1), "already hidden: no step");
        d.undo();
        assert_eq!(hidden_count(&vp(&d, sheet, a)), 0, "undo: nothing hidden");
        d.redo();
        assert_eq!(hidden_count(&vp(&d, sheet, a)), 2, "redo: hidden again");
        let r2 = show_objects(&mut d, sheet, a, Some(&[ids[0]]), "Show in viewport").expect("ok");
        assert_eq!((r2, hidden_count(&vp(&d, sheet, a))), (Some(Shown { shown: 1, total: 1 }), 1), "show one: one left");
        assert_eq!(show_objects(&mut d, sheet, a, None, "Show in viewport").expect("ok"), Some(Shown { shown: 1, total: 0 }));
        assert!(!vp(&d, sheet, a).extra.contains_key("hid"), "show all removes the list");
        d.undo();
        assert_eq!(hidden_count(&vp(&d, sheet, a)), 1, "show all is one undo step");
        let none = hide_objects(&mut d, sheet, a, &[999_999], "Hide in viewport", &mut mint).expect("ok");
        assert_eq!(none.map(|r| r.hidden), Some(0), "an object that is not there is ignored");
        // not a viewport, or not of that space: nothing
        assert_eq!(hide_objects(&mut d, sheet, ids[0], &[ids[1]], "x", &mut mint).expect("ok"), None);
        assert_eq!(hide_objects(&mut d, MODEL, a, &[ids[1]], "x", &mut mint).expect("ok"), None);
        assert_eq!(show_objects(&mut d, sheet, 999_999, None, "x").expect("ok"), None);
        // showing in a viewport that hides nothing, or objects it does not hide: nothing, and no step
        let u1 = d.undo_stack.len();
        assert_eq!(show_objects(&mut d, sheet, b, None, "x").expect("ok"), Some(Shown { shown: 0, total: 0 }));
        assert_eq!(show_objects(&mut d, sheet, a, Some(&[ids[1], 999_999]), "x").expect("ok"), Some(Shown { shown: 0, total: 1 }));
        assert_eq!(d.undo_stack.len(), u1);
    }

    #[test]
    fn an_object_with_no_key_gets_one_in_the_same_undo_step() {
        let (mut d, sheet, ids, a, _) = seeded();
        assert!(d.model().all(|e| !e.extra.contains_key("key")), "no key to start with");
        let n0 = d.undo_stack.len();
        hide_objects(&mut d, sheet, a, &[ids[0]], "VPHIDE", &mut counter()).expect("ok");
        let key = d.space_map(MODEL).and_then(|m| m.get(&ids[0])).and_then(|e| e.extra.get("key").cloned());
        assert_eq!(key, Some(json!("k0")));
        assert_eq!((hidden_of(&vp(&d, sheet, a)), d.undo_stack.len()), (vec!["k0".to_string()], n0 + 1), "key given, hidden, one step");
        assert_eq!(d.undo_stack.last().map(|s| s.label.as_str()), Some("VPHIDE"));
        d.undo();
        assert!(d.model().all(|e| !e.extra.contains_key("key")), "undo takes the key back too");
        assert_eq!(hidden_count(&vp(&d, sheet, a)), 0);
    }

    #[test]
    fn a_key_the_object_has_is_kept_and_a_new_one_never_meets_another() {
        let (mut d, sheet, ids, a, _) = seeded();
        d.change("keys", |d| {
            for (id, k) in [(ids[0], json!("f0")), (ids[1], json!("k0")), (ids[2], json!("not a key!"))] {
                let mut o = d.space_map(MODEL).and_then(|m| m.get(&id)).cloned().expect("the line");
                o.extra.insert("key".into(), k);
                d.replace_in(id, o, MODEL)?;
            }
            Ok(())
        })
        .expect("keys");
        // the source gives k0 (taken by the second line), then k1; then "bad key", then k2
        let mut given = vec!["k2", "bad key", "k1", "k0"].into_iter().map(str::to_string).collect::<Vec<_>>();
        let mut mint = move || given.pop().unwrap_or_default();
        // the third line twice: one key for it
        let r = hide_objects(&mut d, sheet, a, &[ids[0], ids[2], ids[2], ids[3]], "x", &mut mint).expect("ok");
        assert_eq!(r, Some(Hidden { hidden: 3, total: 3 }));
        assert_eq!(hidden_of(&vp(&d, sheet, a)), ["f0", "k1", "k2"]);
        let keys: Vec<Value> = d.model().map(|e| e.extra.get("key").cloned().unwrap_or(Value::Null)).collect();
        assert_eq!(keys, [json!("f0"), json!("k0"), json!("k1"), json!("k2")], "an unusable key is replaced; the others are kept");
        assert_eq!(hidden_ids(&d, &vp(&d, sheet, a)), vec![ids[0], ids[2], ids[3]]);
        // a source that only ever gives a key that is taken: the object is left as it is
        let (mut d, sheet, ids, a, _) = seeded();
        hide_objects(&mut d, sheet, a, &[ids[0]], "x", &mut || "same".to_string()).expect("ok");
        let mut calls = 0usize;
        let r = hide_objects(&mut d, sheet, a, &[ids[1]], "x", &mut || {
            calls = calls.saturating_add(1);
            "same".to_string()
        })
        .expect("ok");
        assert_eq!((r, calls), (Some(Hidden { hidden: 0, total: 1 }), MINT_TRIES));
        assert!(!d.space_map(MODEL).and_then(|m| m.get(&ids[1])).expect("the line").extra.contains_key("key"));
    }

    #[test]
    fn a_copy_of_a_viewport_takes_the_list_along() {
        let (mut d, sheet, ids, a, _) = seeded();
        hide_objects(&mut d, sheet, a, &[ids[0], ids[2]], "x", &mut counter()).expect("ok");
        let mut copy = vp(&d, sheet, a);
        copy.id = None;
        let cp = d.change("copy", |d| d.add_in_id(copy, sheet)).expect("copy");
        assert_eq!(hidden_count(&vp(&d, sheet, cp)), 2, "a copy hides the same two objects");
        show_objects(&mut d, sheet, cp, None, "x").expect("ok");
        assert_eq!((hidden_count(&vp(&d, sheet, cp)), hidden_count(&vp(&d, sheet, a))), (0, 2), "the original is left alone");
        // a viewport in the model is never hidden, and a model object hidden in a viewport stays in the model
        let mvp = d.change("m", |d| d.add_in_id(vp_at(0.0), MODEL)).expect("a viewport in the model");
        let u = d.undo_stack.len();
        assert_eq!(hide_objects(&mut d, sheet, a, &[mvp], "x", &mut counter()).expect("ok"), Some(Hidden { hidden: 0, total: 2 }));
        assert_eq!(d.undo_stack.len(), u);
    }

    /// The reference's `doc.add` gives every new object a key of its own, so a copy of a hidden object shows. Here the
    /// copy has no key until it is hidden itself.
    #[test]
    fn a_copy_of_a_hidden_object_is_not_hidden() {
        let (mut d, sheet, ids, a, _) = seeded();
        hide_objects(&mut d, sheet, a, &[ids[0]], "x", &mut counter()).expect("ok");
        let mut copy = d.space_map(MODEL).and_then(|m| m.get(&ids[0])).cloned().expect("the line");
        assert_eq!(copy.extra.get("key"), Some(&json!("k0")));
        copy.id = None;
        let cp = d.change("COPY", |d| d.add_id(copy)).expect("copy");
        assert!(!d.space_map(MODEL).and_then(|m| m.get(&cp)).expect("the copy").extra.contains_key("key"), "no shared key");
        assert_eq!(hidden_ids(&d, &vp(&d, sheet, a)), vec![ids[0]], "only the original is hidden");
        // hidden in its turn, it gets a key that is not the original's
        let mut again = vec!["k1", "k0"].into_iter().map(str::to_string).collect::<Vec<_>>();
        hide_objects(&mut d, sheet, a, &[cp], "x", &mut move || again.pop().unwrap_or_default()).expect("ok");
        assert_eq!(hidden_of(&vp(&d, sheet, a)), ["k0", "k1"]);
        assert_eq!(hidden_ids(&d, &vp(&d, sheet, a)), vec![ids[0], cp]);
    }

    #[test]
    fn an_untrusted_list_is_cleaned_and_capped() {
        let long = format!("n{}", "a".repeat(60));
        let got = clean_hid(Some(&json!(["ok1", "bad key!", 5, "ok1", "../x", long, "ok.2"])));
        assert_eq!(got, Some(vec!["ok1".to_string(), "ok.2".to_string()]), "only valid, unique keys survive");
        assert_eq!(clean_hid(Some(&json!("x"))), None, "a non-list is dropped");
        assert_eq!(clean_hid(Some(&json!([]))), None);
        assert_eq!(clean_hid(Some(&json!({}))), None);
        assert_eq!(clean_hid(Some(&json!([1, null, "", "a b"]))), None);
        assert_eq!(clean_hid(None), None);
        let many: Vec<Value> = (0..30_000).map(|i| Value::String(format!("k{i}"))).collect();
        assert_eq!(clean_hid(Some(&Value::Array(many))).map(|l| l.len()), Some(MAX_HID), "the list is capped");
        // a viewport whose list is not a list hides nothing
        let bad = Entity::from_value(&json!({"type": "viewport", "x": 0, "y": 0, "w": 1, "h": 1, "cx": 0, "cy": 0, "s": 1, "hid": "nope"}));
        assert_eq!((hidden_of(&bad).len(), hidden_count(&bad), hidden_set(&bad)), (0, 0, None));
    }

    #[test]
    fn thousands_of_hidden_objects() {
        let mut d = Doc::new();
        let (ids, sheet, v) = d
            .change("s", |d| {
                let mut ids = Vec::new();
                for i in 0..5000 {
                    ids.push(d.add_id(line(f64::from(i)))?);
                }
                let space = d.new_space();
                d.set_layouts(vec![Layout { name: "S".into(), paper: paper(), space }])?;
                let v = d.add_in_id(vp_at(50.0), space)?;
                Ok((ids, space, v))
            })
            .expect("seed");
        let r = hide_objects(&mut d, sheet, v, &ids[..4000], "x", &mut counter()).expect("ok");
        assert_eq!(r, Some(Hidden { hidden: 4000, total: 4000 }));
        assert_eq!(hidden_ids(&d, &vp(&d, sheet, v)).len(), 4000);
        assert_eq!(show_objects(&mut d, sheet, v, Some(&ids[..10]), "x").expect("ok"), Some(Shown { shown: 10, total: 3990 }));
    }
}
