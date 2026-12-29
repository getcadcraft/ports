//! revcloud_scale.rs and annoscale.rs (revcloud-scale.js, anno-scale-cad.js `annoScaleOf`, annoscale.js `modelOf` / `validRatio`;
//! CadCraft 0.17.0) against the JavaScript. `tests/data/revcloud_scale_oracle.json`: `node rv_oracle.mjs` runs the JavaScript on real
//! drawings (annotative objects of every kind, annotation scales, units, a sheet in mm or inches open or not, REVCLOUD choices with
//! text, negative and non-finite values, dimension settings) and on a sequence of `setRevcloud` patches. Expected values are what
//! the JavaScript returned.
mod h3common;
use cc_cad::Doc;
use cc_cad_geom::annoscale::*;
use cc_cad_geom::revcloud_scale::*;
use h3common::{fl, same};
use serde_json::{Value, json};

fn ents(name: &str) -> Value {
    let t = |x: f64, y: f64, o: Value| {
        let mut v = json!({"type": "text", "layer": "0", "x": x, "y": y, "h": 2.5, "s": "T"});
        for (k, x) in o.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let d = |o: Value| {
        let mut v =
            json!({"type": "dim", "layer": "0", "kind": "linear", "p1": {"x": 0, "y": 0}, "p2": {"x": 5, "y": 0}, "loc": {"x": 2, "y": 3}});
        for (k, x) in o.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    match name {
        "none" => json!([]),
        "plain" => json!([t(0.0, 0.0, json!({})), t(1.0, 1.0, json!({}))]),
        "ann" => json!([
            t(0.0, 0.0, json!({"ann": true, "as": 100})),
            t(1.0, 1.0, json!({"ann": true, "as": 50})),
            t(2.0, 2.0, json!({"ann": true, "as": 50})),
            t(3.0, 3.0, json!({}))
        ]),
        "tie" => json!([t(0.0, 0.0, json!({"ann": true, "as": 100})), t(1.0, 1.0, json!({"ann": true, "as": 50}))]),
        "dim" => json!([
            d(json!({"ann": true, "as": 20})),
            t(0.0, 0.0, json!({"ann": true, "as": "x"})),
            t(0.0, 0.0, json!({"ann": true, "as": 0.001})),
            t(0.0, 0.0, json!({"ann": 1, "as": 200}))
        ]),
        _ => json!([{"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 1, "ann": true, "as": 10}]),
    }
}

#[test]
fn revcloud_scale_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/revcloud_scale_oracle.json")).unwrap();
    let cases = d["cases"].as_array().unwrap();
    assert!(cases.len() > 1000);
    for (n, c) in cases.iter().enumerate() {
        let sheet = c["sheet"].as_str();
        let layouts =
            json!([{"name": "L1", "paper": {"w": 297, "h": 210, "unit": sheet.unwrap_or("mm"), "x0": 0, "y0": 0}, "entities": []}]);
        let mut doc = Doc::new();
        doc.load(&json!({"entities": ents(c["ents"].as_str().unwrap()), "meta": c["meta"], "layouts": layouts}));
        if !c["noRev"].as_bool().unwrap() {
            doc.current.revcloud = Some(c["rev"].clone());
        }
        if let Some(dim) = c["dim"].as_object() {
            for (k, v) in dim {
                doc.current.dim.insert(k.clone(), v.clone());
            }
        }
        if sheet.is_some() {
            doc.set_space(Some("L1"));
        }
        let s = revcloud_setting(&doc);
        let got = json!({"scale": s.scale(), "arc": s.arc, "paper": s.paper});
        // a setting kept as text ("5") is returned as that text by the JavaScript and as the number it reads as here
        let mut want = c["setting"].clone();
        for k in ["arc", "paper"] {
            if let Some(t) = want[k].as_str().map(str::to_string) {
                want[k] = json!(cc_cad::js::str_to_number(&t));
            }
        }
        same(&got, &want, &format!("case {n} setting {c}"));
        same(&json!(revcloud_ratio(&doc)), &c["ratio"], &format!("case {n} ratio"));
        let want_arc = c["arc"].as_str().map_or_else(|| c["arc"].clone(), |t| json!(cc_cad::js::str_to_number(t)));
        same(&json!(revcloud_arc(&doc)), &want_arc, &format!("case {n} arc {c}"));
        same(&json!(anno_scale_of(&doc)), &c["anno"], &format!("case {n} annoScaleOf"));
        assert_eq!(json!(annotatives(&doc).len()), c["annos"], "case {n} annotatives");
    }
    // setRevcloud: the patch over what was there, the version moves each time
    let sets = d["sets"].as_array().unwrap();
    let mut doc = Doc::new();
    doc.load(&json!({"entities": []}));
    for l in sets[0].as_array().unwrap() {
        let v0 = doc.version;
        set_revcloud(&mut doc, l["patch"].as_object().unwrap());
        same(doc.current.revcloud.as_ref().unwrap(), &l["rev"], "setRevcloud");
        assert_eq!(json!(doc.version - v0), l["dv"]);
        let s = revcloud_setting(&doc);
        same(&json!({"scale": s.scale(), "arc": s.arc, "paper": s.paper}), &l["setting"], "setRevcloud setting");
    }
    let l = &sets[1][0];
    let mut doc = Doc::new();
    doc.load(&json!({"entities": []}));
    doc.current.revcloud = Some(json!({"scale": "a", "paper": 4, "keep": 1}));
    let v0 = doc.version;
    set_revcloud(&mut doc, json!({"paper": 8}).as_object().unwrap());
    same(doc.current.revcloud.as_ref().unwrap(), &l["rev"], "setRevcloud keep");
    assert_eq!(json!(doc.version - v0), l["dv"]);
    for m in d["model"].as_array().unwrap() {
        same(&json!(model_of(fl(&m["p"]), fl(&m["r"]), fl(&m["u"]))), &m["out"], &format!("modelOf {m}"));
        assert_eq!(json!(valid_ratio(fl(&m["r"]))), m["valid"], "validRatio {m}");
    }
}
