//! xref_inplace.rs (xref-inplace.js; CadCraft 0.17.0) against the JavaScript. `tests/data/xref_inplace_oracle.json` was made by
//! `node xref_inplace_oracle.mjs > xref_inplace_oracle.json` (linkRefusal, toFileNames, matchFile, ownState, sessionEdits,
//! fileDrawing, missingFrom, notKept, and linkLayer / linkBlock / asInFile through their callers on a stand-in document).

use cc_cad_geom::geom::m_inverse;
use cc_io_cad::xref_inplace::*;
use serde_json::{Value, json};
use std::collections::HashSet;

const ORACLE: &str = include_str!("data/xref_inplace_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}
fn m6(v: &Value) -> [f64; 6] {
    let a = arr(v);
    [0, 1, 2, 3, 4, 5].map(|i| a[i].as_f64().unwrap())
}

#[test]
fn refusals_and_names_match_the_javascript() {
    let o = oracle();
    let blk_ok = json!({"name": "Plan", "xref": {"path": "a.dxf", "loaded": true}, "entities": [{"type": "line"}]});
    let ins = json!({"id": 1, "type": "insert", "block": "Plan", "sx": 1, "sy": 1});
    let with = |blk: Option<Value>, e: Option<Value>, f: &dyn Fn(&mut RefusalInput)| {
        let mut i = RefusalInput { entity: None, block: None, ..Default::default() };
        let (b, e) = (blk, e);
        let leak_b: Option<&'static Value> = b.map(|b| &*Box::leak(Box::new(b)));
        let leak_e: Option<&'static Value> = e.map(|e| &*Box::leak(Box::new(e)));
        i.block = leak_b;
        i.entity = leak_e;
        f(&mut i);
        link_refusal(&i)
    };
    let mut got = std::collections::HashMap::new();
    let nop = |_: &mut RefusalInput| {};
    let blk = |f: &dyn Fn(&mut Value)| {
        let mut b = blk_ok.clone();
        f(&mut b);
        b
    };
    let ins_with = |k: &str, a: Value, b: Value| {
        let mut e = ins.clone();
        e[k] = a;
        if k == "sx" {
            e["sy"] = b;
        }
        e
    };
    got.insert("ok", with(Some(blk_ok.clone()), Some(ins.clone()), &nop));
    got.insert("already", with(Some(blk_ok.clone()), Some(ins.clone()), &|i| i.ref_edit = true));
    got.insert("bedit", with(Some(blk_ok.clone()), Some(ins.clone()), &|i| i.block_edit = true));
    got.insert(
        "both",
        with(Some(blk_ok.clone()), Some(ins.clone()), &|i| {
            i.ref_edit = true;
            i.block_edit = true;
        }),
    );
    got.insert("missing", with(Some(blk_ok.clone()), None, &nop));
    got.insert("line", with(Some(blk_ok.clone()), Some(json!({"id": 1, "type": "line"})), &nop));
    got.insert("noblock", with(None, Some(ins.clone()), &nop));
    got.insert("plainblock", with(Some(json!({"name": "Plan", "entities": [{}]})), Some(ins.clone()), &nop));
    got.insert("nested", with(Some(blk(&|b| b["xref"] = json!({"of": "Other", "loaded": true}))), Some(ins.clone()), &nop));
    got.insert("ifc", with(Some(blk(&|b| b["xref"] = json!({"loaded": true, "ifc": true}))), Some(ins.clone()), &nop));
    got.insert("unloaded", with(Some(blk(&|b| b["xref"] = json!({"loaded": false}))), Some(ins.clone()), &nop));
    got.insert("empty", with(Some(blk(&|b| b["entities"] = json!([]))), Some(ins.clone()), &nop));
    got.insert("nonuniform", with(Some(blk_ok.clone()), Some(ins_with("sx", json!(2), json!(1))), &nop));
    got.insert("negscale", with(Some(blk_ok.clone()), Some(ins_with("sx", json!(-2), json!(2))), &nop));
    got.insert("nearuniform", with(Some(blk_ok.clone()), Some(ins_with("sx", json!(1), json!(1.000000000001))), &nop));
    got.insert("strscale", with(Some(blk_ok.clone()), Some(ins_with("sx", json!("2"), json!(2))), &nop));
    got.insert("nullscale", with(Some(blk_ok.clone()), Some(ins_with("sx", json!(null), json!(1))), &nop));
    got.insert("live", with(Some(blk_ok.clone()), Some(ins.clone()), &|i| i.live_hook = true));
    got.insert("nanscale", with(Some(blk_ok.clone()), Some(ins_with("sx", json!("x"), json!(1))), &nop));
    for r in arr(&o["refusal"]) {
        let name = r["name"].as_str().unwrap();
        let want = r["r"].as_str();
        assert_eq!(got[name], want, "{name}");
    }
    for t in arr(&o["toFileNames"]) {
        same(&to_file_names(t["root"].as_str().unwrap(), &t["e"]), &t["r"], "toFileNames");
    }
}

#[test]
fn matching_and_own_state_match_the_javascript() {
    let o = oracle();
    for m in arr(&o["matches"]) {
        let name = m["name"].as_str().unwrap();
        let got = match_file(&m["raw"], arr(&m["ents"]), "Plan");
        let want: Option<Vec<usize>> = m["r"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap() as usize).collect());
        assert_eq!(got, want, "{name}");
    }
    let model = [json!({"id": 1, "type": "line", "layer": "A", "x1": 0}), json!({"id": 2, "type": "line", "layer": ""})];
    let layouts = [json!({"name": "L1", "paper": {"w": 1}, "entities": [{"id": 5, "type": "x"}, {"id": 6, "type": "y"}]})];
    let layers =
        [json!({"name": "0", "color": 7}), json!({"name": "Plan|A"}), json!({"name": "Plan"}), json!({"name": "Other", "on": true})];
    let blocks = [
        json!({"name": "Plan", "base": {"x": 0, "y": 0}, "entities": []}),
        json!({"name": "Plan|D"}),
        json!({"name": "B", "base": {"x": 1, "y": 2}, "entities": [{"id": 9, "type": "line", "layer": "X"}]}),
    ];
    let d = Own { model: &model, layouts: &layouts, layers: &layers, blocks: &blocks };
    let skip: HashSet<String> = ["1".to_string(), "6".to_string()].into();
    let r = arr(&o["own"]["r"]);
    assert_eq!(own_state(&d, "Plan", None), r[0].as_str().unwrap());
    assert_eq!(own_state(&d, "Plan", Some(&skip)), r[1].as_str().unwrap());
}

fn edits_json(e: &SessionEdits) -> Value {
    json!({"entities": e.entities, "removed": e.removed, "changed": e.changed.iter().map(|(i, c)| json!({"i": i, "entity": c})).collect::<Vec<_>>(), "added": e.added})
}

#[test]
fn session_edits_and_file_drawing_match_the_javascript() {
    let o = oracle();
    for s in arr(&o["scenes"]) {
        let name = s["name"].as_str().unwrap();
        let inv = m_inverse(&m6(&s["m"])).unwrap();
        let items: Vec<SessionItem> = arr(&s["items"])
            .iter()
            .map(|it| SessionItem {
                id: it["id"].as_i64().unwrap(),
                orig: it["orig"].clone(),
                now: match &it["now"] {
                    Value::String(k) if k == "same" => Some(None),
                    Value::String(_) => None,
                    e => Some(Some(e.clone())),
                },
            })
            .collect();
        let others: Vec<(i64, Option<Value>)> = arr(&s["others"])
            .iter()
            .map(|x| (x["id"].as_i64().unwrap(), if x["now"].is_null() { None } else { Some(x["now"].clone()) }))
            .collect();
        let edits = session_edits("Plan", &inv, &items, &others);
        let want = if s["fd"].is_null() {
            &s["edits"]
        } else if s["fd"].get("edits").is_some() {
            &s["fd"]["edits"]
        } else {
            &s["edits"]
        };
        same(&edits_json(&edits), want, &format!("{name} edits"));
        same(&edits_json(&edits), &s["edits"], &format!("{name} edits"));
        if s["match"].is_null() {
            continue;
        }
        let matched: Vec<usize> = arr(&s["match"]).iter().map(|x| x.as_u64().unwrap() as usize).collect();
        let (dl, db, dt) = (s["docLayers"].clone(), s["docBlocks"].clone(), s["docLts"].clone());
        let (fl, fb, ft) = (|n: &str| dl.get(n).cloned(), |n: &str| db.get(n).cloned(), |n: &str| dt.get(n).cloned());
        let look = Lookups { layer: &fl, block: &fb, linetype: &ft };
        let got = match file_drawing(&s["raw"], "Plan", edits, &matched, &look) {
            FileDrawing::Drawing { drawing, edits } => json!({"drawing": drawing, "edits": edits_json(&edits)}),
            FileDrawing::Problem(k, w) => json!({"problem": k, "what": w}),
        };
        same(&got, &s["fd"], &format!("{name} fileDrawing"));
    }
}

#[test]
fn missing_and_not_kept_match_the_javascript() {
    let o = oracle();
    let meant = json!({"entities": [1, 2, 3], "layouts": [{"name": "L1", "entities": [1, 2]}, {"name": "l2", "entities": []}, {"name": "L3", "entities": [1]}],
        "blocks": [{"name": "*Model_Space", "entities": [1]}, {"name": "B", "entities": [1, 2]}, {"name": "X", "xref": {}, "entities": []}, {"name": "Y", "xref": {}, "entities": [1]}, {"name": "Z", "entities": []}, {"name": "q", "entities": [1]}],
        "layers": [{"name": "A"}, {"name": "b"}, {"name": ""}, {}, {"name": "C"}]});
    for m in arr(&o["missing"]) {
        let want: Vec<String> = arr(&m["r"]).iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert_eq!(missing_from(&meant, &m["back"]), want, "{}", m["back"]);
    }
    let m2 = arr(&o["missing2"]);
    assert_eq!(missing_from(&json!({}), &json!({})).len(), m2[0].as_array().unwrap().len());
    assert_eq!(missing_from(&json!({"entities": [1]}), &json!({"entities": []})), vec!["objects 0/1".to_string()]);
    assert_eq!(m2[1][0], json!("objects 0/1"));
    assert!(missing_from(&json!({"layers": [{"name": 5}]}), &json!({"layers": [{"name": "5"}]})).is_empty());
    assert!(m2[2].as_array().unwrap().is_empty());
    for k in arr(&o["notKept"]) {
        assert_eq!(not_kept(&k["raw"]), k["r"].as_str().unwrap(), "{}", k["raw"]);
    }
}

fn define(blocks: &mut Vec<Value>, b: Value) {
    match blocks.iter_mut().find(|x| x["name"] == b["name"]) {
        Some(s) => *s = b,
        None => blocks.push(b),
    }
}

#[test]
fn link_layer_link_block_and_as_in_file_match_the_javascript() {
    let o = oracle();
    for c in arr(&o["follow"]) {
        let name = c["name"].as_str().unwrap();
        let mut layers: Vec<Value> = arr(&c["host"]["layers"]).clone();
        let mut blocks: Vec<Value> = arr(&c["host"]["blocks"]).clone();
        let mut seen = HashSet::new();
        let mut after: Vec<Value> = Vec::new();
        let mut others: Vec<(i64, Option<Value>)> = Vec::new();
        for e in arr(&c["ents"]) {
            let mut x = e.clone();
            let layer = link_layer(&mut layers, "Plan", e.get("layer").and_then(Value::as_str));
            let block = e.get("block").and_then(Value::as_str).map(|b| link_block(&mut blocks, &mut layers, "Plan", b, &mut seen));
            x["layer"] = json!(layer);
            if let Some(b) = block {
                x["block"] = json!(b);
            }
            others.push((e["id"].as_i64().unwrap(), Some(x.clone())));
            after.push(x);
        }
        let ed = session_edits("Plan", &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0], &[], &others);
        let mut plan = blocks.iter().find(|b| b["name"] == "Plan").cloned().unwrap();
        plan["entities"] = json!(ed.entities);
        define(&mut blocks, plan);
        same(&Value::Array(layers), &c["layers"], &format!("{name} layers"));
        same(&Value::Array(blocks), &c["blocks"], &format!("{name} blocks"));
        same(&Value::Array(after), &c["after"], &format!("{name} entities"));
    }
    for c in arr(&o["asInFile"]) {
        let mut blocks: Vec<Value> = arr(&c["before"]).clone();
        let mut plan = blocks[0].clone();
        plan["entities"] = json!([]);
        define(&mut blocks, plan);
        as_in_file(&mut blocks, "Plan", &c["written"]);
        same(&Value::Array(blocks), &c["after"], "asInFile");
    }
}
