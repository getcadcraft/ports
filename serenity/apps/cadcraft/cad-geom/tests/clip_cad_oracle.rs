//! clip_cad.rs (clip-cad.js, CadCraft 0.17.0) against the JavaScript. `tests/data/clip_cad_oracle.json` was made by
//! `node tests/oracle_js/clip_cad_oracle.mjs <0.17.0 app dir> > tests/data/clip_cad_oracle.json`: 49 calls (shapes of a lone object and of a group,
//! masks made, nested, refused as a cycle, asked about by mask or object, listed, members set, shape shown, released) on one drawing; each answer
//! and every object's clip record after each call, and the undo steps taken. Math.random is a fixed sequence there and here.
use cc_cad::Doc;
use cc_cad::doc::MODEL;
use cc_cad_geom::clip_cad::*;
use cc_cad_geom::vectorfx::CLIP_APP;
use serde_json::{Value, json};

fn mask_json(m: &MaskInfo) -> Value {
    json!({ "mask": m.mask, "shape": m.shape, "shapes": m.shapes, "members": m.members, "showShape": m.show_shape,
        "parent": m.parent, "depth": m.depth })
}

#[test]
fn clip_cad_like_the_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/clip_cad_oracle.json")).unwrap();
    let mut doc = Doc::new();
    let mut base = all["base"].clone();
    // the oracle's drawing as the JavaScript left it before the calls: its objects, layers aside
    let ents = base.as_array_mut().unwrap();
    for e in ents.iter_mut() {
        e.as_object_mut().unwrap().remove("id");
    }
    doc.load(&json!({ "layers": [{ "name": "0", "color": 7 }, { "name": "LOCK", "color": 1, "locked": true }], "entities": ents }));
    doc.undo_stack.clear();
    let mut seed = 12345.0_f64;
    let mut random = move || {
        seed = (seed * 1_103_515_245.0 + 12345.0) % 2_147_483_648.0;
        seed / 2_147_483_648.0
    };
    let mut masks: Vec<String> = Vec::new();
    let ids = |v: &Value| -> Vec<u64> { v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect() };
    for step in all["calls"].as_array().unwrap() {
        let call = step["call"].as_array().unwrap();
        let op = call[0].as_str().unwrap();
        let a = &call[1..];
        let mask_ref = |v: &Value| -> String {
            match v.as_str() {
                Some(s) if s.starts_with('#') => masks.get(s[1..].parse::<usize>().unwrap()).cloned().unwrap_or_else(|| s.to_string()),
                Some(s) => s.to_string(),
                None => String::new(),
            }
        };
        let object_or_mask = |v: &Value| -> (Option<u64>, String) {
            match v.as_u64() {
                Some(n) => (Some(n), String::new()),
                None => (None, mask_ref(v)),
            }
        };
        let got: Value = match op {
            "shapeSet" => json!(shape_set(&doc, a[0].as_u64().unwrap(), MODEL)),
            "makeMask" => {
                match make_mask(&mut doc, a[0].as_u64().unwrap(), &ids(&a[1]), a[2].as_bool().unwrap(), MODEL, &mut random).unwrap() {
                    Made::Mask { id, shapes, members } => {
                        masks.push(id.clone());
                        json!({ "id": id, "shapes": shapes, "members": members })
                    }
                    Made::Error(e) => json!({ "error": e }),
                }
            }
            "maskMates" => json!(mask_mates(&doc, &ids(&a[0]), MODEL)),
            "maskOf" => {
                let (obj, name) = object_or_mask(&a[0]);
                let r = obj.map_or(MaskRef::Mask(&name), MaskRef::Object);
                mask_of(&doc, r, MODEL).map_or(Value::Null, |m| mask_json(&m))
            }
            "listMasks" => Value::Array(list_masks(&doc, MODEL).iter().map(mask_json).collect()),
            "outermost" => json!(outermost_masks(&doc, &ids(&a[0]), MODEL)),
            "setMembers" => match set_members(&mut doc, &mask_ref(&a[0]), &ids(&a[1]), MODEL).unwrap() {
                Members::Changed { added, removed } => json!({ "added": added, "removed": removed }),
                Members::Error(e) => json!({ "error": e }),
            },
            "setShowShape" => json!(set_show_shape(&mut doc, &mask_ref(&a[0]), a[1].as_bool().unwrap(), MODEL).unwrap()),
            "release" => {
                let (obj, name) = object_or_mask(&a[0]);
                let r = obj.map_or(MaskRef::Mask(&name), MaskRef::Object);
                json!(release_mask(&mut doc, r, MODEL).unwrap())
            }
            other => panic!("{other}"),
        };
        assert_eq!(got, step["result"], "{call:?}");
        let clips: Vec<Value> =
            doc.all().iter().map(|e| json!([e.id, e.get("xd").and_then(|x| x.get(CLIP_APP)).cloned().unwrap_or(Value::Null)])).collect();
        assert_eq!(Value::Array(clips), step["clips"], "{call:?} clip records");
        assert_eq!(json!(doc.undo_stack.len()), step["steps"], "{call:?} undo steps");
    }
}
