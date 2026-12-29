//! anno_scale_lists.rs and anno_viewport.rs (the scale-list, show-all, view and viewport-scale parts of anno-scale-cad.js, 0.17.0)
//! against the JavaScript: `tests/data/anno_scale_lists_oracle.json` came from `anno_scale_lists_oracle.mjs`
//! (`node anno_scale_lists_oracle.mjs <0.17.0 app dir> > data/anno_scale_lists_oracle.json`).

use cc_cad::Doc;
use cc_cad::entity::{Entity, Obj};
use cc_cad_geom::anno_scale_cad::{anno_scale_of, with_annotative};
use cc_cad_geom::anno_scale_lists::*;
use cc_engine::anno_viewport::viewport_scale;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{what}: {x} vs {y}");
        }
        (Value::Object(x), Value::Object(y)) => {
            let ks: Vec<&String> = x.keys().chain(y.keys()).collect();
            for k in ks {
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{what}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what} length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        // a NaN: this model keeps it as the text "$NaN", the oracle (JSON) as null
        (Value::String(x), Value::Null) if x == "$NaN" => {}
        _ => assert_eq!(a, b, "{what}"),
    }
}
const KEYS: [&str; 10] = ["id", "type", "h", "ww", "s", "ann", "as", "asl", "st", "block"];
fn pick(v: &Value) -> Value {
    let mut m = serde_json::Map::new();
    for k in KEYS {
        if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
            m.insert(k.into(), x.clone());
        }
    }
    Value::Object(m)
}
fn snap(d: &Doc) -> Value {
    json!({ "ents": d.model().map(|e| pick(&e.to_value())).collect::<Vec<_>>(),
        "annoScale": d.meta.get("annoScale").cloned().unwrap_or(Value::Null), "annoAll": d.meta.get("annoAll").cloned().unwrap_or(Value::Null) })
}
fn num_or_null(v: &Value) -> Option<f64> {
    v.as_f64()
}
fn shown(s: Shown) -> Value {
    match s {
        Shown::Same => json!("same"),
        Shown::Hidden => json!("hidden"),
        Shown::Resized(e) => pick(&e.to_value()),
    }
}

#[test]
fn anno_scale_lists_match() {
    let w: Value = serde_json::from_str(include_str!("data/anno_scale_lists_oracle.json")).unwrap();
    let mut doc = Doc::new();
    doc.load(&json!({ "entities": w["ents"], "layouts": w["layouts"], "meta": { "units": "mm", "lunits": 2, "annoScale": 25 } }));
    let ids: Vec<u64> = doc.model().filter_map(|e| e.id).collect();
    assert_eq!(json!(ids), w["ids"]);
    let vps: Vec<(u64, f64)> = w["vps"].as_array().unwrap().iter().map(|v| (v["id"].as_u64().unwrap(), v["s"].as_f64().unwrap())).collect();
    let mut multi = AnnoMulti::default();

    // pure helpers
    for c in w["clean"].as_array().unwrap() {
        let got = clean_scale_list(Some(&c["in"]).filter(|v| !v.is_null()));
        let want =
            if c["out"].is_null() { None } else { Some(c["out"].as_array().unwrap().iter().filter_map(Value::as_f64).collect::<Vec<_>>()) };
        assert_eq!(got, want, "clean {}", c["in"]);
    }
    for c in w["same"].as_array().unwrap() {
        assert_eq!(same_scale(c["a"].as_f64().unwrap(), c["b"].as_f64().unwrap()), c["r"].as_bool().unwrap(), "same {c}");
    }
    for c in w["hookCases"].as_array().unwrap() {
        let objs: Vec<Option<(bool, Obj)>> = c["ops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.get("after").and_then(Value::as_object).map(|a| (o.get("meta").is_some(), a.clone())))
            .collect();
        let ops: Vec<HookOp> =
            objs.iter().map(|o| HookOp { meta: o.as_ref().is_some_and(|x| x.0), after: o.as_ref().map(|x| &x.1) }).collect();
        let mut m = AnnoMulti::default();
        anno_hook(&mut m, &ops);
        assert_eq!(m.on, c["on"].as_bool().unwrap(), "hook {c}");
    }

    let query = |doc: &Doc, multi: &AnnoMulti| -> Value {
        Value::Array(
            ids.iter()
                .map(|id| {
                    let e: &Entity = doc.get(*id).unwrap();
                    let lists: Vec<bool> = [25.0, 50.0, 100.0, 33.0, 1.0].iter().map(|n| lists_scale(doc, e, *n)).collect();
                    json!({ "id": id, "list": scale_list_of(doc, e), "lists": lists,
                        "paper": paper_size_of(doc, e), "hidden": anno_hidden(doc, multi, e), "as": anno_scale_of(doc), "showAll": anno_show_all(doc),
                        "with1": pick(&with_annotative(doc, e, true).to_value()), "with0": pick(&with_annotative(doc, e, false).to_value()) })
                })
                .collect(),
        )
    };
    let views = |doc: &Doc, multi: &AnnoMulti| -> Value {
        let vs = |id: u64, s: f64| viewport_scale(doc, Some(id), s, None);
        let apply = |v: &Option<AnnoView>| -> Value {
            match v {
                None => Value::Null,
                Some(v) => Value::Array(ids.iter().map(|id| shown(v.show(doc.get(*id).unwrap()))).collect()),
            }
        };
        let model = anno_view(doc, multi, None, &vs);
        let vp: Vec<Value> = vps
            .iter()
            .map(|(id, s)| {
                let key = anno_vp_key(multi, Some(*id), *s);
                let g = anno_view(doc, multi, key, &vs);
                json!({ "key": key.map(|(i, s)| json!({ "id": i, "s": s })), "scale": viewport_scale(doc, Some(*id), *s, None), "view": apply(&g) })
            })
            .collect();
        json!({ "model": apply(&model), "vp": vp,
            "noKey": [Value::Null, json!(anno_vp_key(multi, Some(1), 0.0)), json!(anno_vp_key(multi, None, 1.0)), json!(anno_vp_key(multi, Some(4), 2.0).map(|(i, s)| json!({ "id": i, "s": s })))],
            "vs": [Value::Null, json!(viewport_scale(&*doc, Some(999), 0.02, None)), json!(viewport_scale(doc, Some(999), -1.0, None)), json!(viewport_scale(doc, Some(999), 1e-9, None)), json!(viewport_scale(doc, None, 0.02, None))] })
    };
    let edit = |r: Result<ScaleEdit, cc_cad::DocError>, add: bool| -> Value {
        match r.unwrap() {
            ScaleEdit::Scale => json!({ "error": "scale" }),
            ScaleEdit::Done { changed, refused, other } => {
                json!({ "ok": true, "changed": changed, "refused": refused, if add { "full" } else { "last" }: other })
            }
        }
    };

    let steps = w["steps"].as_array().unwrap();
    let mut it = steps.iter();
    let mut check = |doc: &Doc, multi: &AnnoMulti, name: &str, r: Value| {
        let s = it.next().unwrap();
        assert_eq!(s["name"].as_str().unwrap(), name);
        same(&r, &s["r"], &format!("{name} result"));
        same(&snap(doc), &s["snap"], &format!("{name} snap"));
        assert_eq!(multi.on, s["multi"].as_bool().unwrap(), "{name} multi");
    };
    check(&doc, &multi, "init", Value::Null);
    check(&doc, &multi, "query0", query(&doc, &multi));
    check(&doc, &multi, "views0", views(&doc, &multi));
    for to in [f64::NAN, 0.0, -5.0, 25.0, 50.0, 100.0, 1.0, 1e6, 0.01, 25.0] {
        let r = match set_anno_scale(&mut doc, to).unwrap() {
            SetAnno::Scale => json!({ "error": "scale" }),
            SetAnno::Done { changed, from, to } => json!({ "ok": true, "changed": changed, "from": from, "to": to }),
        };
        let name = format!("setAnnoScale {}", if to == 1e6 { "1000000".to_string() } else { format!("{to}") }.replace("NaN", "NaN"));
        check(&doc, &multi, &name, r);
    }
    check(&doc, &multi, "query1", query(&doc, &multi));
    let id = |i: usize| ids[i];
    let sets: Vec<(f64, Vec<u64>, &str)> = vec![
        (100.0, ids.clone(), "100"),
        (50.0, ids.clone(), "50"),
        (33.0, vec![id(0), id(1), 999, id(3)], "33"),
        (0.0, ids.clone(), "0"),
        (f64::NAN, ids.clone(), "NaN"),
        (25.0, ids.clone(), "25"),
        (200.0, vec![id(6), id(10)], "200"),
    ];
    for (n, sel, name) in &sets {
        let r = edit(add_object_scale(&mut doc, &mut multi, sel, *n), true);
        check(&doc, &multi, &format!("add {name}"), r);
    }
    for n in 1..=40 {
        add_object_scale(&mut doc, &mut multi, &[id(0)], f64::from(1000 + n)).unwrap();
    }
    let r = edit(add_object_scale(&mut doc, &mut multi, &[id(0)], 5000.0), true);
    check(&doc, &multi, "add many", r);
    check(&doc, &multi, "query2", query(&doc, &multi));
    let sets: Vec<(f64, Vec<u64>, &str)> = vec![
        (100.0, ids.clone(), "100"),
        (50.0, vec![id(0), id(1)], "50"),
        (1.0, vec![id(2)], "1"),
        (33.0, ids.clone(), "33"),
        (7.0, ids.clone(), "7"),
        (f64::NAN, ids.clone(), "NaN"),
        (200.0, ids.clone(), "200"),
        (25.0, ids.clone(), "25"),
    ];
    for (n, sel, name) in &sets {
        let r = edit(remove_object_scale(&mut doc, &mut multi, sel, *n), false);
        check(&doc, &multi, &format!("remove {name}"), r);
    }
    check(&doc, &multi, "query3", query(&doc, &multi));
    check(&doc, &multi, "views3", views(&doc, &multi));
    let show = |changed: bool| if changed { json!({ "ok": true }) } else { json!({ "ok": true, "same": true }) };
    let r = show(set_anno_show_all(&mut doc, &mut multi, false).unwrap());
    check(&doc, &multi, "showAll off", r);
    let r = show(set_anno_show_all(&mut doc, &mut multi, false).unwrap());
    check(&doc, &multi, "showAll off again", r);
    check(&doc, &multi, "query4", query(&doc, &multi));
    check(&doc, &multi, "views4", views(&doc, &multi));
    let SetAnno::Done { changed, from, to } = set_anno_scale(&mut doc, 50.0).unwrap() else { panic!("scale") };
    check(&doc, &multi, "setAnnoScale 50 hidden", json!({ "ok": true, "changed": changed, "from": from, "to": to }));
    check(&doc, &multi, "views5", views(&doc, &multi));
    let r = show(set_anno_show_all(&mut doc, &mut multi, true).unwrap());
    check(&doc, &multi, "showAll on", r);
    let r = show(set_anno_show_all(&mut doc, &mut multi, true).unwrap());
    check(&doc, &multi, "showAll on again", r);
    check(&doc, &multi, "views6", views(&doc, &multi));
    check(&doc, &multi, "query5", query(&doc, &multi));
    assert!(it.next().is_none());

    for c in w["dim"].as_array().unwrap() {
        let st: Obj = c["st"].as_object().unwrap().clone();
        // the JS asked the same drawing (annotation scale 50 by now); the last one after setting its scale to 40
        let mut d2 = doc.clone();
        if let Some(a) = c.get("as") {
            d2.meta.insert("annoScale".into(), a.clone());
        }
        same(&Value::Object(new_dim_anno(&d2, &st)), &c["r"], &format!("newDimAnno {}", c["st"]));
    }
    let _ = num_or_null;
}
