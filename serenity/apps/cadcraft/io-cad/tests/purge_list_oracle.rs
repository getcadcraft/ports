//! purge_list.rs (purge-list.js, CadCraft 0.17.0) against the JavaScript. `tests/data/purge_list_oracle.json` was made by
//! `node tests/oracle_js/purge_list_oracle.mjs <0.17.0 app dir> > tests/data/purge_list_oracle.json`: one drawing holding unused things of every
//! kind (and things only an unused block uses); `unused` with and without sizes, then `purge` of everything, of picks, and nested.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_cad::Doc;
use cc_cad::doc::StyleTable;
use cc_cad_geom::materials;
use cc_io_cad::purge_list::{purge, unused};
use serde_json::{Value, json};

fn line(layer: &str, extra: Value) -> Value {
    let mut o = json!({ "type": "line", "layer": layer, "x1": 0, "y1": 0, "x2": 5, "y2": 5 });
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}
fn ins(name: &str) -> Value {
    json!({ "type": "insert", "layer": "0", "name": name, "x": 0, "y": 0, "sx": 1, "sy": 1, "rot": 0 })
}
fn blk(name: &str, ents: Vec<Value>, extra: Value) -> Value {
    let mut o = json!({ "name": name, "base": { "x": 0, "y": 0 }, "entities": ents });
    for (k, v) in extra.as_object().unwrap() {
        o[k] = v.clone();
    }
    o
}
fn text(style: &str) -> Value {
    json!({ "type": "text", "layer": "0", "x": 0, "y": 0, "h": 2, "s": "hi", "style": style })
}
fn mk() -> Doc {
    let mut d = Doc::new();
    let none = json!({});
    d.load(&json!({
        "layers": [{"name":"0","color":7},{"name":"Used","color":1},{"name":"Unused1","color":2},{"name":"Unused10","color":3},{"name":"Unused2","color":3},{"name":"OnlyInBlock","color":4},
            {"name":"Frz","color":5},{"name":"LovLayer","color":6},{"name":"Defpoints","color":7},{"name":"Link|Wall","color":1},{"name":"Cur","color":2},{"name":"ByKind","color":2},
            {"name":"MatL","color":2,"mat":"Brick"},{"name":"LtLayer","color":2,"linetype":"LTONLAYER"}],
        "entities": [line("Used", none.clone()), line("0", json!({"frz":["Frz"],"lov":{"LovLayer":{"lt":"LOVLT"}}})), text("UsedFont"), ins("UsedBlock"), line("0", json!({"lt":"DASHED"})),
            ins("LinkBlk"), line("Used", json!({"mat":"Oak"}))],
        "blocks": [blk("UsedBlock", vec![line("0", none.clone())], none.clone()),
            blk("Outer", vec![line("OnlyInBlock", json!({"lt":"BLKLT"})), ins("Inner"), text("BlockFont")], none.clone()),
            blk("Inner", vec![line("0", none.clone())], none.clone()), blk("Lonely", vec![line("0", none.clone())], none.clone()), blk("Self", vec![ins("Self")], none.clone()),
            blk("CADCRAFT_X", vec![line("0", none.clone())], none.clone()), blk("*Model_Space2", vec![], none.clone()),
            blk("LinkBlk", vec![line("Link|Wall", none.clone())], json!({"xref":{"path":"x.dxf"}})),
            blk("b10", vec![], none.clone()), blk("b2", vec![], none.clone()), blk("B1", vec![], none.clone())],
    }));
    d.current.layer = "Cur".into();
    d.current.text_style = Some("CurFont".into());
    d.current.dimstyle = Some("CurDim".into());
    d.current.linetype = Some("CURLT".into());
    d.current.dim = json!({ "tstyle": "DimFont", "blk1": "Inner2" }).as_object().unwrap().clone();
    d.change("S", |d| {
        for n in ["Standard", "UsedFont", "BlockFont", "CurFont", "DimFont", "UnusedFont", "UnusedFont2", "Font10", "Font9"] {
            d.set_style(StyleTable::TextStyles, n, Some(&json!({ "font": "arial", "h": 0, "wf": 1, "obl": 0 })))?;
        }
        for n in ["Standard", "CurDim", "UnusedDim", "KeptDim"] {
            d.set_style(StyleTable::DimStyles, n, Some(&if n == "KeptDim" { json!({ "txsty": "DimFont" }) } else { json!({}) }))?;
        }
        for n in ["DASHED", "CURLT", "LOVLT", "BLKLT", "LTONLAYER", "UNUSEDLT", "CONTINUOUS", "UnusedLt2"] {
            d.set_style(StyleTable::Linetypes, n, Some(&json!({ "name": n, "description": n.to_lowercase(), "pattern": [5, -2] })))?;
        }
        let mut m = cc_cad::Obj::new();
        m.insert("mleaderStyles".into(), json!({ "cur": "Mine", "std": { "content": "text", "tstyle": "UnusedFont2" }, "list": { "Standard": {}, "Mine": { "tstyle": "Font10" }, "Unused": {}, "Gone": { "block": "Lonely" } } }));
        m.insert("tableStyles".into(), json!([{ "name": "Standard" }, { "name": "TS1", "textStyle": "Font9" }, { "name": "TS2" }]));
        m.insert("tableStyle".into(), json!("TS1"));
        m.insert("kindLayers".into(), json!({ "dim": "ByKind", "x": { "y": "Deep" } }));
        d.set_meta(&m)?;
        let mut m = cc_cad::Obj::new();
        m.insert("materials".into(), json!({ "list": materials::clean_list(&json!([{ "name": "Brick" }, { "name": "Oak" }, { "name": "Free" }, { "name": "Free2" }])) }));
        d.set_meta(&m)
    })
    .unwrap();
    d.undo_stack.clear();
    d
}
fn keys(d: &serde_json::Map<String, Value>) -> Vec<String> {
    d.keys().cloned().collect()
}
fn names(d: &Doc) -> Value {
    let ml = d.meta.get("mleaderStyles").and_then(|m| m.get("list")).and_then(Value::as_object).map(keys).unwrap_or_default();
    let ts: Vec<Value> =
        d.meta.get("tableStyles").and_then(Value::as_array).map(|a| a.iter().map(|s| s["name"].clone()).collect()).unwrap_or_default();
    let mat: Vec<Value> = d
        .meta
        .get("materials")
        .and_then(|m| m.get("list"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|s| s["name"].clone()).collect())
        .unwrap_or_default();
    json!({
        "block": d.blocks.keys().collect::<Vec<_>>(), "layer": d.layers.keys().collect::<Vec<_>>(), "linetype": d.linetypes.keys().collect::<Vec<_>>(),
        "textStyle": d.text_styles.keys().collect::<Vec<_>>(), "dimStyle": d.dim_styles.keys().collect::<Vec<_>>(), "mleaderStyle": ml, "tableStyle": ts, "material": mat,
        "cur": d.current.layer, "steps": d.undo_stack.len(),
    })
}
fn unused_json(d: &Doc, sizes: bool) -> Value {
    Value::Array(
        unused(d, sizes, &[])
            .iter()
            .map(|u| json!({ "kind": u.kind, "count": u.count, "bytes": u.bytes, "items": u.items.iter().map(|i| json!({ "name": i.name, "bytes": i.bytes })).collect::<Vec<_>>() }))
            .collect(),
    )
}

#[test]
fn unused_and_purge_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/purge_list_oracle.json")).unwrap();
    for u in o["unused"].as_array().unwrap() {
        let sizes = u["opt"]["sizes"].as_bool().unwrap();
        let got = unused_json(&mk(), sizes);
        let want = &u["result"];
        // names, counts and the order must match; byte counts come from our own DXF writer, so they are only required to be positive
        let strip = |v: &Value| -> Value {
            Value::Array(
                v.as_array()
                    .unwrap()
                    .iter()
                    .map(|k| {
                        json!([k["kind"], k["count"], k["items"].as_array().unwrap().iter().map(|i| i["name"].clone()).collect::<Vec<_>>()])
                    })
                    .collect(),
            )
        };
        assert_eq!(strip(&got), strip(want), "unused sizes={sizes}");
        if sizes {
            for k in got.as_array().unwrap() {
                assert!(k["bytes"].as_f64().unwrap() > 0.0, "{k}");
            }
        } else {
            assert!(got.as_array().unwrap().iter().all(|k| k["bytes"].as_f64() == Some(0.0)));
        }
    }
    for p in o["purge"].as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let picks: Option<Vec<(String, String)>> = p["picks"]
            .as_array()
            .map(|a| a.iter().map(|x| (x["kind"].as_str().unwrap().to_string(), x["name"].as_str().unwrap().to_string())).collect());
        let nested = p["opt"]["nested"].as_bool().unwrap_or(false);
        let mut d = mk();
        let r = purge(&mut d, picks.as_deref(), nested, &[]).unwrap();
        let removed: Vec<Value> = r.removed.iter().map(|(k, n)| json!({ "kind": k, "name": n })).collect();
        assert_eq!(Value::Array(removed), p["result"]["removed"], "{name}: removed");
        assert_eq!(r.freed as f64, p["result"]["freed"].as_f64().unwrap(), "{name}: freed");
        assert_eq!(names(&d), p["after"], "{name}: what is left");
        let left: Vec<Value> =
            unused(&d, false, &[]).iter().map(|u| json!([u.kind, u.items.iter().map(|i| i.name.clone()).collect::<Vec<_>>()])).collect();
        assert_eq!(Value::Array(left), p["unusedAfter"], "{name}: unused after");
    }
}
