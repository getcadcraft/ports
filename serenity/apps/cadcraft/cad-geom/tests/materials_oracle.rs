//! materials.rs (materials.js, CadCraft 0.17.0) against the JavaScript. `tests/data/materials_oracle.json` was made by
//! `node tests/oracle_js/materials_oracle.mjs <0.17.0 app dir> > tests/data/materials_oracle.json`: the cleaning functions on hostile records
//! and names, scripts of table edits on a drawing whose layers, objects and blocks name materials (the table, every `mat` and the undo steps
//! after each call), the file block's payload both ways, and opening a file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_cad::Doc;
use cc_cad::doc::MODEL;
use cc_cad_geom::materials::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        // the oracle writes NaN as a string
        (Value::Null, Value::String(s)) if s == "NaN" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

fn mk() -> Doc {
    let mut d = Doc::new();
    let l = |x1: f64, mat: Option<Value>, layer: &str| {
        let mut o = json!({ "type": "line", "layer": layer, "x1": 0, "y1": 0, "x2": x1, "y2": x1 });
        if let Some(m) = mat {
            o["mat"] = m;
        }
        o
    };
    d.load(&json!({
        "layers": [{ "name": "0", "color": 7 }, { "name": "Walls", "color": 1, "mat": "Brick" }, { "name": "Glass", "color": 2, "mat": "GLASS" }, { "name": "Plain", "color": 3 }],
        "entities": [l(1.0, Some(json!("brick")), "0"), l(1.0, None, "Walls"), l(1.0, Some(json!("ByLayer")), "Walls"), l(1.0, Some(json!("ByBlock")), "Plain"),
            l(1.0, Some(json!("Global")), "Plain"), l(1.0, Some(json!("Oak")), "Plain"), l(1.0, Some(json!("")), "Plain"), l(1.0, Some(json!(5)), "Glass"),
            l(1.0, Some(json!("Steel")), "Plain")],
        "blocks": [{ "name": "B1", "base": { "x": 0, "y": 0 }, "entities": [l(1.0, Some(json!("BRICK")), "0"), l(1.0, None, "0")] },
            { "name": "B2", "base": { "x": 0, "y": 0 }, "entities": [l(2.0, Some(json!("Oak")), "0")] }],
    }));
    let list = clean_list(
        &json!([{ "name": "Brick", "color": "#aa0000" }, { "name": "Glass", "tr": 0.5 }, { "name": "Steel", "shine": 0.9 }, { "name": "Unused" },
        { "name": "Oak" }, { "name": "Used3", "map": { "pic": "p.png" } }]),
    );
    d.meta.insert("materials".into(), json!({ "list": list }));
    d.undo_stack.clear();
    d
}
fn snap(d: &Doc) -> Value {
    json!({
        "list": d.meta.get("materials").cloned().unwrap_or(Value::Null),
        "ents": d.all().iter().map(|e| json!([e.id, e.get("mat").cloned().unwrap_or(Value::Null)])).collect::<Vec<_>>(),
        "layers": d.layers.values().map(|l| json!([l.name, l.extra.get("mat").cloned().unwrap_or(Value::Null)])).collect::<Vec<_>>(),
        "blocks": d.blocks.values().map(|b| json!([b.name, b.entities.iter().map(|e| e.get("mat").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "steps": d.undo_stack.len(),
    })
}

#[test]
fn pure_functions_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/materials_oracle.json")).unwrap();
    let p = &o["pure"];
    let maps = [
        json!(null),
        json!(5),
        json!({}),
        json!({ "pic": "" }),
        json!({ "pic": "a.png" }),
        json!({ "pic": "a.png", "w": 0, "h": 1e15, "turn": 9999, "ox": -5e12, "oy": "x" }),
    ];
    for (i, m) in maps.iter().enumerate() {
        same(&clean_map(m).unwrap_or(Value::Null), &p["cleanMap"][i], &format!("cleanMap {i}"));
    }
    let big = "x".repeat(300);
    assert_eq!(clean_map(&json!({ "pic": big.repeat(5) })).unwrap()["pic"].as_str().unwrap().len(), 1024);
    same(&clean_map(&json!({ "pic": "p", "w": "x", "h": null })).unwrap(), &p["cleanMap"][7], "cleanMap 7");
    let want = p["cleanMaterial"].as_array().unwrap();
    let mats: Vec<Value> = vec![
        json!(null),
        json!(5),
        json!("x"),
        json!({}),
        json!({ "name": "" }),
        json!({ "name": "ByLayer" }),
        json!({ "name": " global " }),
        json!({ "name": "ok" }),
        json!({ "name": 5 }),
        json!({ "name": big }),
        json!({ "name": "a", "color": "#ABCDEF" }),
        json!({ "name": "a", "color": "red" }),
        json!({ "name": "a", "color": "#abcdeg" }),
        json!({ "name": "a", "shine": 2, "tr": -1 }),
        json!({ "name": "a", "shine": "x", "tr": null }),
        json!({ "name": "a", "note": format!("{big}{big}{big}{big}") }),
        json!({ "name": "a", "note": 0 }),
        json!({ "name": "a", "map": { "pic": "q.png" } }),
        json!({ "name": "a", "extra": [[10, "x"], [1100, "y"], [0, "z"], [5, 3.5], [6, true], "q", [7, format!("long{big}")], [1.5, "a"], [3]] }),
        json!({ "name": "a", "extra": [[10, "x"]] }),
        json!({ "name": "a", "extra": "no" }),
        json!({ "name": "a", "extra": (0..600).map(|i| json!([i + 1, "v"])).collect::<Vec<_>>() }),
        json!({ "name": null }),
        json!({ "name": null }),
        json!({ "name": "x".repeat(255) }),
        json!({ "name": "é".repeat(300) }),
    ];
    assert_eq!(mats.len(), want.len());
    for (i, m) in mats.iter().enumerate() {
        same(&clean_material(m).unwrap_or(Value::Null), &want[i], &format!("cleanMaterial {i}"));
    }
    let lists =
        [json!(null), json!("x"), json!([]), json!([{ "name": "A" }, { "name": "a" }, { "name": "B" }, null, { "name": "ByBlock" }])];
    for (i, l) in lists.iter().enumerate() {
        same(&Value::Array(clean_list(l)), &p["cleanList"][i], &format!("cleanList {i}"));
    }
    let many: Vec<Value> = (0..1100).map(|i| json!({ "name": format!("m{i}") })).collect();
    let got = clean_list(&Value::Array(many));
    assert_eq!(got.len() as f64, p["cleanList"][4]["count"].as_f64().unwrap());
    same(&got[0], &p["cleanList"][4]["first"], "first");
    same(got.last().unwrap(), &p["cleanList"][4]["last"], "last");
    let names: Vec<Value> = [
        json!("Steel"),
        json!(" Steel"),
        json!("Steel "),
        json!(""),
        json!("a".repeat(255)),
        json!("a".repeat(256)),
        json!("a<b"),
        json!("a/b"),
        json!("a\\b"),
        json!("a\"b"),
        json!("a:b"),
        json!("a;b"),
        json!("a?b"),
        json!("a*b"),
        json!("a|b"),
        json!("a,b"),
        json!("a=b"),
        json!("a`b"),
        json!("a\u{1}b"),
        json!("ByLayer"),
        json!("BYBLOCK"),
        json!(" global"),
        json!("Global"),
        json!("ok name"),
        json!(5),
        json!(null),
        json!(null),
        json!("é"),
        json!("\u{a0}x"),
    ]
    .to_vec();
    let want = p["validName"].as_array().unwrap();
    assert_eq!(names.len(), want.len());
    for (i, n) in names.iter().enumerate() {
        assert_eq!(valid_name(n), want[i].as_bool().unwrap(), "validName {i} {n}");
    }
    for (i, n) in ["ByLayer", " bylayer ", "global", "GLOBAL", "byblock", "x", ""].iter().enumerate() {
        assert_eq!(reserved(n), p["reserved"][i].as_bool().unwrap(), "reserved {n}");
    }
    for (i, n) in ["a/b/c.png", "a\\b\\c.png", "c.png", "", "", "", "a/b\\c", "/"].iter().enumerate() {
        assert_eq!(base_name(n), p["baseName"][i].as_str().unwrap_or(""), "baseName {n}");
    }
    let mut d = Doc::new();
    d.meta.insert("materials".into(), json!({ "list": [clean_material(&json!({ "name": "Steel" })), clean_material(&json!({ "name": "Steel 2" })), clean_material(&json!({ "name": "Material" }))] }));
    let free: Vec<String> = ["Steel", "steel", "Wood", "", "", "", &"x".repeat(300), "5"].iter().map(|s| free_name(&d, s, None)).collect();
    for (i, f) in free.iter().enumerate() {
        assert_eq!(f, p["freeName"][i].as_str().unwrap(), "freeName {i}");
    }
    assert_eq!(free_name(&d, "a", Some(&|n: &str| n != "a 7")), p["freeName"][8].as_str().unwrap());
}

#[test]
fn table_edits_and_queries_like_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/materials_oracle.json")).unwrap();
    for (si, rows) in o["scripts"].as_array().unwrap().iter().enumerate() {
        let mut d = mk();
        for row in rows.as_array().unwrap() {
            let c = row["call"].as_array().unwrap();
            let op = c[0].as_str().unwrap();
            let s = |i: usize| c[i].as_str().unwrap_or("").to_string();
            let what = format!("script {si} {c:?}");
            let got: Value = match op {
                "add" => d.change("A", |d| add_material(d, &c[1]).map(|n| json!(n))).unwrap(),
                "edit" => d.change("E", |d| edit_material(d, &s(1), &c[2]).map(|b| json!(b))).unwrap(),
                "copy" => d.change("C", |d| copy_material(d, &s(1)).map(|n| json!(n))).unwrap(),
                "rename" => d.change("R", |d| rename_material(d, &s(1), &s(2)).map(|b| json!(b))).unwrap(),
                "remove" => d.change("D", |d| remove_material(d, &s(1)).map(|b| json!(b))).unwrap(),
                "used" => {
                    let u = used_by(&d, &s(1), &[]);
                    json!({ "ids": u.ids, "inBlocks": u.in_blocks, "layers": u.layers, "solids": u.solids, "count": use_count(&u) })
                }
                "unused" => json!(unused(&d, &[])),
                "effective" => {
                    let id = c[1].as_u64().unwrap();
                    let bm = c.get(2).cloned();
                    json!(effective(&d, d.get_in(MODEL, id), bm))
                }
                "withUsedNames" => Value::Array(with_used_names(&d, list_of(&d))),
                "fileRecord" => file_record(&d).unwrap_or(Value::Null),
                "payload" => {
                    let r = &row["result"];
                    let pay = materials_payload(&d).unwrap();
                    let back = materials_from_payload(&pay).unwrap_or(Value::Null);
                    let rev: Vec<String> = pay.iter().rev().cloned().collect();
                    json!({ "payload": pay.iter().map(|p| json!([p])).collect::<Vec<_>>(), "back": back, "shuffled": materials_from_payload(&rev).unwrap_or(Value::Null),
                        "junk": materials_from_payload(&["x".to_string()]).unwrap_or(Value::Null), "none": materials_from_payload(&[]).unwrap_or(Value::Null),
                        "bad": materials_from_payload(&["CCMTL:1:{nope".to_string()]).unwrap_or(Value::Null),
                        "notObj": materials_from_payload(&["CCMTL:1:5".to_string()]).unwrap_or(Value::Null),
                        "eight": materials_from_payload(&["CCMTL:12345678:{}".to_string()]).unwrap_or(Value::Null), "_": r["payload"] })
                }
                "texturePictures" => json!(texture_pictures(&d)),
                other => panic!("{other}"),
            };
            let mut want = row["result"].clone();
            let mut got = got;
            if op == "payload" {
                got["_"] = Value::Null;
                want["_"] = Value::Null;
            }
            same(&got, &want, &what);
            let s = snap(&d);
            for k in ["list", "ents", "layers", "blocks", "steps"] {
                same(&s[k], &row[k], &format!("{what} {k}"));
            }
        }
    }
    // opening a file
    let gots = [
        json!(null),
        json!({ "list": [{ "name": "Brick", "color": "#000001" }, { "name": "Z" }], "layers": { "Plain": "Z", "Walls": "ByLayer", "Nope": "Q", "Glass": 5 } }),
        json!({ "list": "x" }),
        json!({ "layers": { "Plain": "Oak" } }),
    ];
    for (i, g) in gots.iter().enumerate() {
        let mut d = mk();
        materials_on_load(&mut d, if g.is_null() { None } else { Some(g) });
        let s = snap(&d);
        for k in ["list", "ents", "layers", "blocks"] {
            same(&s[k], &o["onLoad"][i][k], &format!("onLoad {i} {k}"));
        }
    }
    let mut d = Doc::new();
    materials_on_load(&mut d, None);
    assert!(d.meta.get("materials").is_none());
    assert_eq!(snap(&d)["list"], o["onLoad"][4]["list"]);
    // solids
    let st = |k: &str, v: &str| (k.to_string(), v.to_string());
    let want = &o["solid"]["name"];
    assert_eq!(solid_material_name(&[st("a", "b"), st(SOLID_KEY, "Steel")]), want[0].as_str().map(str::to_string));
    assert_eq!(solid_material_name(&[]), None);
    assert!(want[1].is_null() && want[2].is_null() && want[3].is_null());
    let d = mk();
    let eff = [
        (Some("Steel"), None),
        (Some("ByLayer"), Some("Walls")),
        (None, Some("Walls")),
        (None, Some("Plain")),
        (None, Some("nope")),
        (None, None),
        (Some("nope"), None),
    ];
    for (i, (own, tag)) in eff.iter().enumerate() {
        same(&json!(effective_solid(&d, *own, *tag)), &o["solid"]["eff"][i], &format!("effectiveSolid {i}"));
    }
    assert_eq!(assign_solid_text(&[st("a", "b"), st(SOLID_KEY, "x")], Some("Y")), vec![st("a", "b"), st(SOLID_KEY, "Y")]);
    assert_eq!(assign_solid_text(&[st(SOLID_KEY, "x")], None), vec![]);
}
