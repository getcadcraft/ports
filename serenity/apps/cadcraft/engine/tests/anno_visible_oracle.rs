//! `Doc::visible` / `editable` with the annotative clause (doc.js, ORS.26) against the JavaScript: `tests/data/anno_visible_oracle.json` came
//! from `node anno_visible_oracle.mjs <0.17.0 app dir> > data/anno_visible_oracle.json`.
use cc_cad::doc::Doc;
use cc_cad::entity::Entity;
use serde_json::{Value, json};

#[test]
fn visibility_of_annotative_objects_matches_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/anno_visible_oracle.json")).unwrap();
    cc_engine::anno_visible::install();
    let mut doc = Doc::new();
    let t = |extra: Value| {
        let mut v = json!({ "type": "text", "layer": "0", "x": 0, "y": 0, "text": "a", "h": 2 });
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        Entity::from_value(&v)
    };
    doc.change("s", |d| {
        d.add(t(json!({})))?;
        d.add(t(json!({ "ann": true, "as": 50 })))?;
        d.add(t(json!({ "ann": true, "as": 100 })))?;
        d.add(t(json!({ "ann": true, "as": 100, "asl": [25, 100] })))?;
        d.add(t(json!({ "ann": true, "as": 100, "asl": [50, 100] })))?;
        d.add(Entity::from_value(&json!({ "type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1, "ann": true, "as": 100 })))?;
        Ok(())
    })
    .unwrap();
    let metas = [
        None,
        Some(json!({ "annoScale": 50 })),
        None,
        Some(json!({ "annoAll": false })),
        Some(json!({ "annoScale": 100 })),
        Some(json!({ "annoAll": null })),
    ];
    for (i, s) in all["steps"].as_array().unwrap().iter().enumerate() {
        if let Some(m) = &metas[i] {
            let mut patch = m.as_object().unwrap().clone();
            // `annoAll: undefined` clears the key
            if patch.get("annoAll") == Some(&Value::Null) {
                patch.insert("annoAll".into(), Value::Bool(true));
            }
            doc.change("m", |d| d.set_meta(&patch)).unwrap();
        }
        let got: Vec<Value> = doc.entities().map(|e| json!([e.id, doc.visible(e), doc.editable(e)])).collect();
        assert_eq!(Value::Array(got), s["vis"], "{}", s["label"]);
    }
}
