//! textstyles.rs and anno_scale_cad.rs (textstyles.js and the annotation-scale part of anno-scale-cad.js, 0.17.0) against the
//! JavaScript: `tests/data/textstyles_oracle.json` came from `textstyles_oracle.mjs`.

use cc_cad::Doc;
use cc_cad::entity::{Entity, Obj};
use cc_cad_geom::anno_scale_cad::*;
use cc_cad_geom::textstyles::*;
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
        _ => assert_eq!(a, b, "{what}"),
    }
}
fn mk(w: &Value, meta: Value) -> Doc {
    let mut d = Doc::new();
    d.load(&json!({ "entities": w["ents"], "textStyles": w["styles"], "meta": meta }));
    d
}
fn out_json(o: &StyleOut) -> Value {
    let mut m = serde_json::Map::new();
    match o.error {
        Some(e) => {
            m.insert("error".into(), json!(e));
        }
        None => {
            m.insert("ok".into(), json!(true));
        }
    }
    if let Some(n) = &o.name {
        m.insert("name".into(), json!(n));
    }
    if let Some(n) = o.n {
        m.insert("n".into(), json!(n));
    }
    if let Some(n) = o.uses {
        m.insert("uses".into(), json!(n));
    }
    Value::Object(m)
}
const KEYS: [&str; 13] = ["id", "type", "x", "y", "h", "s", "style", "font", "wf", "obl", "ann", "as", "ww"];
fn pick(v: &Value) -> Value {
    let mut m = serde_json::Map::new();
    for k in KEYS {
        if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
            m.insert(k.into(), x.clone());
        }
    }
    Value::Object(m)
}
fn obj(o: &Obj) -> Value {
    Value::Object(o.clone())
}
fn snap(d: &Doc) -> Value {
    let mut cur = d.current.text_style.clone();
    if cur.is_none() {
        cur = None;
    }
    let ents: Vec<Value> = d.all().iter().map(|e| pick(&e.to_value())).collect();
    let list: Vec<Value> = list_styles(d)
        .iter()
        .map(|r| {
            let mut m = serde_json::Map::new();
            m.insert("name".into(), json!(r.name));
            m.insert("current".into(), json!(r.current));
            m.insert("uses".into(), json!(r.uses));
            for (k, v) in &r.style {
                m.insert(k.clone(), v.clone());
            }
            Value::Object(m)
        })
        .collect();
    json!({ "cur": cur, "styles": d.text_styles.iter().map(|(n, v)| json!([n, v])).collect::<Vec<_>>(), "ents": ents, "list": list, "curName": current_name(d), "fixed": fixed_height(d), "props": obj(&new_text_props(d)) })
}
fn strip_ents(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(a) = v["ents"].as_array_mut() {
        for e in a.iter_mut() {
            *e = pick(e);
        }
    }
    v
}

#[test]
fn textstyles_match() {
    let w: Value = serde_json::from_str(include_str!("data/textstyles_oracle.json")).unwrap();
    let mut doc = mk(&w, json!({ "units": "mm", "lunits": 2, "annoScale": 25 }));
    let ids: Vec<u64> = doc.all().iter().filter(|e| e.geo.type_name() == Some("text")).filter_map(|e| e.id).collect();
    assert_eq!(json!(ids), w["ids"]);
    let steps = w["steps"].as_array().unwrap();
    let mut it = steps.iter();
    let mut next = |doc: &Doc, r: Value| {
        let s = it.next().unwrap();
        let name = s["name"].as_str().unwrap().to_string();
        if !s["r"].is_null() || !r.is_null() {
            same(&r, &s["r"], &format!("{name} result"));
        }
        same(&snap(doc), &strip_ents(&s["snap"]), &name);
    };
    next(&doc, Value::Null);
    for n in ["notes", "ANN", "Standard", "nope", "", "beta"] {
        let f = find_name(&doc, Some(n));
        let s = style_of(&doc, n);
        next(&doc, json!({ "f": f, "s": s.map(|o| Value::Object(o)) }));
    }
    let r = set_current(&mut doc, "notes");
    next(&doc, out_json(&r));
    let r = set_current(&mut doc, "nope");
    next(&doc, out_json(&r));
    let r = set_current(&mut doc, "ann");
    next(&doc, out_json(&r));
    let un: Vec<usize> = ["Notes", "Ann", "Standard", "Zed", "x"].iter().map(|n| users_not_annotative(&doc, n)).collect();
    next(&doc, json!({ "n": un }));
    let r = new_style(&mut doc, "a/b", None);
    next(&doc, out_json(&r));
    let r = new_style(&mut doc, " ", None);
    next(&doc, out_json(&r));
    let r = new_style(&mut doc, "NOTES", None);
    next(&doc, out_json(&r));
    let r = new_style(&mut doc, "Fresh", Some("Notes"));
    next(&doc, out_json(&r));
    let r = new_style(&mut doc, "Plain", None);
    next(&doc, out_json(&r));
    let r = new_style(&mut doc, "Bad", Some("nope"));
    next(&doc, out_json(&r));
    let patch = |v: Value| v.as_object().unwrap().clone();
    let r = modify_style(&mut doc, "notes", &patch(json!({ "font": "Verdana;{x}", "h": 4, "wf": 0.5, "obl": 0.3 })));
    next(&doc, out_json(&r));
    let r = modify_style(&mut doc, "Notes", &patch(json!({ "h": -1, "wf": 99, "obl": 9 })));
    next(&doc, out_json(&r));
    let r = modify_style(&mut doc, "nope", &patch(json!({})));
    next(&doc, out_json(&r));
    let r = modify_style(&mut doc, "Standard", &patch(json!({ "font": "Arial", "h": 3, "wf": 1.5 })));
    next(&doc, out_json(&r));
    let r = modify_style(&mut doc, "Ann", &patch(json!({ "h": 3 })));
    next(&doc, out_json(&r));
    let r = modify_style(&mut doc, "Zed", &patch(json!({ "ann": true, "h": 2.5 })));
    next(&doc, out_json(&r));
    let r = modify_style(&mut doc, "Zed", &patch(json!({ "ann": false })));
    next(&doc, out_json(&r));
    let r = make_users_annotative(&mut doc, "Notes");
    next(&doc, out_json(&r));
    let r = make_users_annotative(&mut doc, "Fresh");
    next(&doc, out_json(&r));
    let r = make_users_annotative(&mut doc, "nope");
    next(&doc, out_json(&r));
    let r = apply_style(&mut doc, &[ids[0], ids[5], 999], "fresh");
    next(&doc, out_json(&r));
    let r = apply_style(&mut doc, &[999], "Fresh");
    next(&doc, out_json(&r));
    let r = apply_style(&mut doc, &ids, "nope");
    next(&doc, out_json(&r));
    let r = apply_style(&mut doc, &[ids[1], ids[2]], "Standard");
    next(&doc, out_json(&r));
    for n in ["Ann", "standard", "nope", "plain", "Fresh", "beta"] {
        let r = delete_style(&mut doc, n);
        next(&doc, out_json(&r));
    }
    // annotation scale
    let d2 = mk(&w, json!({ "units": "mm", "lunits": 2 }));
    let d3 = mk(&w, json!({ "units": "mm", "lunits": 2, "annoScale": 0 }));
    let d4 = mk(&w, json!({ "units": "in", "lunits": 4, "annoScale": 48 }));
    for (d, j) in [&d2, &d3, &d4, &doc].iter().zip(w["anno"].as_array().unwrap()) {
        same(&json!({ "scale": anno_scale_of(d), "n": annotatives(d).len() }), j, "anno");
    }
    let mut k = 0;
    for d in [&d2, &d4] {
        for e in d.all().iter().filter(|e| e.geo.type_name() == Some("text")).take(4) {
            for on in [true, false] {
                let got = with_annotative(d, e, on).to_value();
                same(&pick(&got), &pick(&w["with"][k]), &format!("withAnnotative {k}"));
                k += 1;
            }
        }
    }
    for r in w["isAnno"].as_array().unwrap() {
        let t = r[0].as_str().unwrap();
        let mut e = Entity::new(cc_cad::entity::Geo::Other);
        e.extra.insert("type".into(), json!(t));
        assert_eq!(is_anno_type(&e), r[1].as_bool().unwrap(), "isAnnoType {t}");
    }
    for r in w["valid"].as_array().unwrap() {
        let v: f64 = match r[0].as_str().unwrap() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            s => s.parse().unwrap(),
        };
        let mut d = Doc::new();
        d.meta.insert("annoScale".into(), cc_cad::entity::num(v));
        close(anno_scale_of(&d), r[1].as_f64().unwrap());
    }
    let mut k = 0;
    for d in [&d2, &d4] {
        for _ in 0..4 {
            for _ in 0..3 {
                for _ in 0..3 {
                    let r = &w["heights"][k];
                    k += 1;
                    let st = r[0].as_object().unwrap();
                    let h = r[1].as_f64();
                    let sc = r[2].as_f64();
                    // the JS passes h = undefined for the default, 0 for an explicit 0, so null = the style's own
                    close(model_height_of(d, st, h, sc), r[3].as_f64().unwrap());
                }
            }
        }
    }
    assert_eq!(k, w["heights"].as_array().unwrap().len());
}
fn close(a: f64, b: f64) {
    assert!(a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{a} vs {b}");
}
