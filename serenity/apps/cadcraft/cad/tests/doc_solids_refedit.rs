//! `Doc::solids` / `set_solids` (doc.js `setSolids`: one undo step) and the REFEDIT state (`ref_edit`, `ref_hidden`,
//! `ref_faded`, the working set).

use cc_cad::doc::{Doc, IdSet, RefEdit};
use cc_cad::entity::Entity;
use serde_json::json;

#[test]
fn set_solids_is_undoable() {
    let mut d = Doc::new();
    assert!(d.solids.is_empty());
    assert!(d.set_solids(vec![]).is_err(), "outside a change");
    let list = vec![json!({ "type": "3dsolid", "layer": "0", "acis": { "format": "sat", "data": "x" } })];
    d.change("SOLIDS", |d| d.set_solids(list.clone())).unwrap();
    assert_eq!(d.solids, list);
    d.undo();
    assert!(d.solids.is_empty());
    d.redo();
    assert_eq!(d.solids, list);
    d.load(&json!({}));
    assert!(d.solids.is_empty());
}

#[test]
fn ref_edit_hides_the_reference_and_fades_the_rest() {
    let mut d = Doc::new();
    let (a, b) = d
        .change("ADD", |d| {
            let a = d.add(Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1 })))?;
            let b = d.add(Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 2, "y2": 2 })))?;
            Ok((a, b))
        })
        .unwrap();
    let (ia, ib) = (a.id.unwrap(), b.id.unwrap());
    assert!(d.editable(&a) && d.visible(&a));
    let mut ids = IdSet::new();
    assert!(ids.add(ib) && !ids.add(ib));
    d.ref_edit = Some(RefEdit {
        ref_id: ia,
        name: "B".into(),
        map: d.space,
        ids,
        m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        mark: 0,
        attdefs0: vec![],
        link: None,
    });
    assert!(d.ref_hidden(&a) && !d.visible(&a));
    assert!(!d.ref_hidden(&b) && d.visible(&b) && !d.ref_faded(&b) && d.editable(&b));
    // an object drawn while editing joins the working set
    let c = d.change("ADD", |d| d.add(Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 3, "y2": 3 })))).unwrap();
    assert!(d.editable(&c));
    assert_eq!(d.ref_edit.as_ref().unwrap().ids.iter().collect::<Vec<_>>(), vec![ib, c.id.unwrap()]);
    d.load(&json!({}));
    assert!(d.ref_edit.is_none());
}
