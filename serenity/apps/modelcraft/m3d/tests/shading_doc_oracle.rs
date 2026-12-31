//! JS-oracle test for `cc_m3d::shading_doc` (shading/doc.js and shading/inside.js of the 0.17.0 tree, run under Node).
//! Expected values are in `data/shading_doc_oracle.json`, made with
//! `node tests/oracle_js/o_shading_doc.mjs > tests/data/shading_doc_oracle.json` (`MC_APP` names the app folder).
//! Floats to 1e-9; the key order of `toJSON` is compared as lists. The JS ran under a fixed `Math.random` (an LCG), the
//! same sequence drives the Rust table.

mod smlib_support;

use std::cell::RefCell;
use std::rc::Rc;

use cc_m3d::shading_doc::*;
use cc_m3d::shading_graph::{new_graph, next_id};
use cc_m3d::shading_nodes::Img;
use serde_json::{Value, json};
use smlib_support::*;

const ORACLE: &str = include_str!("data/shading_doc_oracle.json");
const UUID: &str = "0123abcd-4567-89ab-cdef-0123456789AB";

fn lcg() -> Box<dyn FnMut() -> f64> {
    let mut seed: u32 = 12345;
    Box::new(move || {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345) & 0x7fff_ffff;
        f64::from(seed) / 2147483648.0
    })
}
fn keys(v: &Value) -> Value {
    json!(v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()))
}
fn snap(t: &MaterialTable) -> Value {
    let j = t.to_json();
    json!({
        "size": t.size(), "ids": t.list().iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
        "revs": t.list().iter().map(|m| m.rev).collect::<Vec<_>>(),
        "names": t.list().iter().map(|m| m.graph["name"].clone()).collect::<Vec<_>>(),
        "source": t.list().iter().map(|m| m.source.clone().unwrap_or(Value::Null)).collect::<Vec<_>>(),
        "inside": t.list().iter().map(|m| m.inside.clone().unwrap_or(Value::Null)).collect::<Vec<_>>(),
        "decals": t.decal_list(), "json": j.clone().unwrap_or(Value::Null),
        "jsonKeys": j.as_ref().map(keys).unwrap_or(Value::Null),
        "matKeys": j.as_ref().map(|v| Value::Array(v["materials"].as_array().map(|a| a.iter().map(keys).collect()).unwrap_or_default())).unwrap_or(Value::Null),
        "pics": t.picture_ids(),
    })
}
fn same(name: &str, exp: &Value, got: &Value) {
    assert_same(name, exp, got);
    // arrays compare by length already; key order of objects is checked where it matters (toJSON)
}
fn pic() -> Img {
    Img { w: 4, h: 4, data: (0..64u32).map(|i| ((i * 37) & 255) as u8).collect() }
}
fn dec(a: &str, over: Value) -> Value {
    let mut d = json!({ "id": "dabcdef01", "name": "Logo", "material": a, "path": ["p1", 2], "o": [0.1, 0.2, 0.3], "n": [0, 0, 1], "u": [1, 0, 0], "size": [1, 2] });
    if let (Some(o), Some(p)) = (d.as_object_mut(), over.as_object()) {
        for (k, v) in p {
            if v.is_null() {
                o.remove(k);
            } else {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    d
}

#[test]
fn pure_cleaners() {
    let o: Value = parse(ORACLE);
    let srcs = [
        json!(null),
        json!(5),
        json!({}),
        json!({"library":"librarycraft"}),
        json!({"library":"librarycraft","uuid":UUID,"version":1}),
        json!({"library":"librarycraft","uuid":UUID,"version":2,"license":"CC-BY-4.0-and-more-text-here","attribution":"x".repeat(600),"url":"https://example.org/a"}),
        json!({"library":"librarycraft","uuid":UUID,"version":1,"url":"http://example.org"}),
        json!({"library":"librarycraft","uuid":UUID,"version":0}),
        json!({"library":"librarycraft","uuid":UUID,"version":1.5}),
        json!({"library":"librarycraft","uuid":"zz","version":1}),
        json!({"library":"other","uuid":UUID,"version":1}),
        json!({"library":"librarycraft","uuid":UUID,"version":3,"license":7,"attribution":null,"url":format!("https://{}", "y".repeat(600))}),
    ];
    let got: Vec<Value> = srcs.iter().map(|s| clean_source(Some(s)).unwrap_or(Value::Null)).collect();
    same("sources", &o["sources"], &Value::Array(got));
    let ins = [
        json!(null),
        json!(3),
        json!({}),
        json!({"tint":null}),
        json!({"tint":"#ABCDEF"}),
        json!({"tint":"bad"}),
        json!({"tint":"#112233","tintDepth":0}),
        json!({"tint":"#112233","tintDepth":1e9}),
        json!({"fog":1e-9}),
        json!({"fog":0.5,"fogColor":"#00FF00"}),
        json!({"fog":-3}),
        json!({"glow":2}),
        json!({"glow":0.4,"glowDepth":"x"}),
        json!({"glow":null}),
        json!({"fog":0}),
        json!({"fog":"inf"}),
        json!({"tint":"","glow":0.1}),
    ];
    // the script's NaN, undefined and Infinity inputs (rows 13 to 15) are not JSON: their twins are null / a string, which the
    // cleaner treats the same (not a finite number)
    for (i, s) in ins.iter().enumerate() {
        let c = clean_inside(Some(s));
        same(
            &format!("insides[{i}]"),
            &o["insides"][i],
            &json!({ "clean": c.clone().unwrap_or(Value::Null), "body": needs_body(c.as_ref()) }),
        );
    }
    let nb = [
        needs_body(None),
        needs_body(Some(&json!({"tint":null,"fog":0}))),
        needs_body(Some(&json!({"tint":"#fff","fog":0}))),
        needs_body(Some(&json!({"tint":null,"fog":2}))),
    ];
    same("needsBody", &o["needsBody"], &json!(nb));
    same("presets", &o["presets"], &Value::Array(inside_presets()));
    let ids = ["m12345678", "m1234567", "m123456789", "M12345678", "mabcdefgh", "m1234567_"];
    same("idRe", &o["idRe"], &json!(ids.iter().map(|s| is_material_id_form(s)).collect::<Vec<_>>()));
    same("limit", &o["limit"], &json!(LIMIT));
}

fn load_cases(lj: &Value) -> Vec<Option<Value>> {
    let lm = &lj["materials"];
    let big: Vec<Value> = (0..515).map(|i| json!({"id": format!("m{i:08}"), "graph": new_graph(&format!("g{i}"))})).collect();
    let mut with_decals = vec![];
    if let Some(ds) = lj["decals"].as_array() {
        with_decals.extend(ds.iter().cloned());
        with_decals.push(ds[0].clone());
        let mut x = ds[0].clone();
        x["id"] = json!("d11111111");
        x["material"] = json!("mnotthere");
        with_decals.push(x);
    }
    let mut m0 = lm[0].clone();
    m0["inside"] = json!({"fog": 3});
    m0["source"] = json!({"library":"librarycraft","uuid":UUID,"version":2});
    vec![
        Some(lj.clone()),
        Some(Value::Null),
        None,
        Some(json!(5)),
        Some(json!("x")),
        Some(json!([])),
        Some(json!({})),
        Some(json!({"format":"cc-materials"})),
        Some(json!({"format":"cc-materials","materials":"no"})),
        Some(json!({"format":"other","materials":[]})),
        Some(
            json!({"format":"cc-materials","materials":[null,5,{},{"id":3},{"id":"bad"},{"id":"m00000001","graph":null},{"id":"m00000001","graph":{}},lm[1],lm[1]],"decals":[null,3]}),
        ),
        Some(json!({"format":"cc-materials","materials":[m0],"decals":with_decals})),
        Some(json!({"format":"cc-materials","materials":big})),
    ]
}

#[test]
fn the_table_follows_the_javascript() {
    let o: Value = parse(ORACLE);
    let s = &o["steps"];
    let log: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
    let resolver: Box<dyn Fn(&str) -> Option<Img>> = Box::new(|k| if k == "img:pic" { Some(pic()) } else { None });
    let mut t = MaterialTable::new(Some(resolver), lcg());
    let lg = Rc::clone(&log);
    t.on_change(Box::new(move |id| lg.borrow_mut().push(id.map(String::from))));
    let a = t.create("Wall paint", None, None);
    let b = t.create(
        "",
        None,
        Some(&json!({"library":"librarycraft","uuid":UUID,"version":4,"license":"MIT","attribution":"A","url":"https://u"})),
    );
    let mut gr = new_graph("Imported");
    let nid = next_id(&gr);
    if let Some(n) = gr["nodes"].as_array_mut() {
        n.push(json!({"id":nid,"type":"image","x":40,"y":40,"values":{},"params":{"image":"img:pic","space":"color"}}));
    }
    if let Some(n) = gr["links"].as_array_mut() {
        n.push(json!({"from":[nid,"color"],"to":[1,"base_color"]}));
    }
    let c = t.create(&"x".repeat(100), Some(&gr), None);
    same("created.ids", &s["created"]["ids"], &json!([a, b, c]));
    same("created.snap", &s["created"]["snap"], &snap(&t));
    same("created.log", &s["created"]["log"], &json!(log.borrow().clone()));
    assert_eq!(keys(&s["created"]["snap"]["json"]), keys(&snap(&t)["json"]));
    t.set_inside(&a, Some(&json!({"tint":"#58A98C","tintDepth":0.05})));
    let d = t.duplicate(&a);
    let e = t.duplicate(&b);
    let f = t.duplicate("nope");
    let lc = UUID.to_lowercase();
    let fs = json!([t.find_source(&lc, 4), t.find_source(&lc, 9), t.find_source("x", 1)]);
    same("inside", &s["inside"], &json!({"d": d, "e": e, "f": f, "findSource": fs, "snap": snap(&t)}));
    t.rename(&b, &format!("Renamed {}", "z".repeat(90)));
    t.rename("nope", "q");
    let mut g2 = new_graph("Second");
    g2["nodes"][0]["values"]["base_color"] = json!("#336699");
    t.set_graph(&b, &g2);
    t.set_graph("nope", &g2);
    t.set_inside(&b, Some(&json!({"fog":0.2})));
    t.set_inside(&b, None);
    t.set_inside("nope", Some(&json!({"glow":1})));
    same("edits", &s["edits"], &snap(&t));
    // decals
    let dd = [
        t.add_decal(&dec(&a, json!({}))),
        t.add_decal(&dec(&a, json!({}))),
        t.add_decal(&dec(&b, json!({"id": null}))),
        t.add_decal(&dec(&a, json!({"material":"mzzzzzzzz"}))),
        t.add_decal(&json!({"junk":1})),
        t.add_decal(&dec(&a, json!({"id":"bad"}))),
    ];
    same("decalAdd", &s["decalAdd"], &json!({"dd": dd, "snap": snap(&t)}));
    let d0 = dd[0].clone().unwrap_or_default();
    let ups = [
        t.update_decal(&d0, &json!({"size":[3,3],"name":"Changed"})),
        t.update_decal(&d0, &json!({"material":"mnonexist"})),
        t.update_decal("dzzzzzzzz", &json!({})),
        t.update_decal(&d0, &json!({"n":[0,0,0]})),
    ];
    same("decalUpdate", &s["decalUpdate"], &json!({"ups": ups, "one": t.decal(&d0), "none": t.decal("x"), "snap": snap(&t)}));
    t.remove_decal(dd[2].as_deref().unwrap_or(""));
    t.remove_decal("nope");
    same("decalRemove", &s["decalRemove"], &snap(&t));
    // pictures
    let rev = |t: &MaterialTable, id: &str| t.get(id).map(|m| m.rev).unwrap_or(-1);
    let r0 = rev(&t, &c);
    let fresh = t.prepare(None);
    let after = [r0, rev(&t, &c)];
    let again = t.prepare(None);
    let one = t.prepare(Some(&a));
    let touch = [t.touch_image("img:pic"), t.touch_image("img:none")];
    let rev_touch = rev(&t, &c);
    t.forget_image("img:pic");
    let forget = rev(&t, &c);
    t.forget_image("img:zzz");
    let forget_none = rev(&t, &c);
    same(
        "prepare",
        &s["prepare"],
        &json!({"fresh": fresh, "revAfter": after, "again": again, "one": one, "touch": touch, "revTouch": rev_touch, "forget": forget, "forgetNone": forget_none}),
    );
    t.prepare(None);
    // bakes
    let mut bk = |id: &str, n: usize| -> Value {
        match t.bake(id, n) {
            Ok(Some(k)) => {
                json!({"color": k.color, "rough": k.rough, "metal": k.metal, "glass": k.glass, "mapping": k.mapping, "size": k.size, "opacity": k.opacity,
                "flags": {"rough": k.flags_rough, "normal": k.flags_normal, "metal": k.flags_metal, "opacity": k.flags_opacity}, "pbr": k.pbr})
            }
            _ => Value::Null,
        }
    };
    let (ba, bb, bc, bn) = (bk(&a, 64), bk(&b, 32), bk(&c, 64), bk("nope", 64));
    let same_rc = match (t.bake(&a, 64), t.bake(&a, 64)) {
        (Ok(Some(x)), Ok(Some(y))) => Rc::ptr_eq(&x, &y),
        _ => false,
    };
    same("bake", &s["bake"], &json!({"a": ba, "b": bb, "c": bc, "none": bn, "same": same_rc}));
    // entries (the published ones: materials.rs holds them)
    for id in [&a, &b, &c] {
        let Some(en) = t.entry(id) else { panic!("entry {id}") };
        let x = &s["entries"]["entries"][id.as_str()];
        assert_eq!(en.cat, x["cat"].as_str().unwrap_or(""), "{id} cat");
        assert_eq!(en.name, x["name"].as_str().unwrap_or(""), "{id} name");
        assert_eq!(en.color, x["color"].as_str().unwrap_or(""), "{id} color");
        assert_eq!(en.rev, x["rev"].as_i64(), "{id} rev");
        assert!((en.rough - x["rough"].as_f64().unwrap_or(f64::NAN)).abs() < 1e-9, "{id} rough");
        assert!((en.metal - x["metal"].as_f64().unwrap_or(f64::NAN)).abs() < 1e-9, "{id} metal");
        assert!((en.glass - x["glass"].as_f64().unwrap_or(f64::NAN)).abs() < 1e-9, "{id} glass");
        assert_eq!(en.mapping.map(f64::from), x["mapping"].as_f64(), "{id} mapping");
        same(&format!("entry.pbr.{id}"), &x["pbrBase"], &en.pbr.as_ref().map(|p| p["base_color"].clone()).unwrap_or(Value::Null));
        let pk: Vec<String> = en.pbr.as_ref().and_then(|p| p.as_object()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        same(&format!("entry.pbrKeys.{id}"), &x["pbrKeys"], &json!(pk));
        let lay = en.layers.as_ref().and_then(|f| f(32));
        assert_eq!(lay.is_some(), !x["lay"].is_null(), "{id} layers present");
    }
    assert!(t.entry("nope").is_none());
    let keep = t.to_json().unwrap_or(Value::Null);
    t.remove(&a);
    t.remove("nope");
    same("removed", &s["removed"], &snap(&t));
    // load
    let mut l = MaterialTable::new(None, lcg());
    let cases = load_cases(&keep);
    let exp = s["load"].as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), exp.len());
    for (i, (j, x)) in cases.iter().zip(&exp).enumerate() {
        let (count, dropped) = l.load(j.as_ref());
        same(&format!("load[{i}].r"), &x["r"], &json!({"count": count, "dropped": dropped}));
        let jj = l.to_json();
        let small = j.as_ref().and_then(|v| v["materials"].as_array()).is_some_and(|m| m.len() < 20);
        let got = json!({
            "size": l.size(), "ids": l.list().iter().take(4).map(|m| m.id.clone()).collect::<Vec<_>>(), "decals": l.decal_list().len(),
            "jsonKeys": jj.as_ref().map(keys).unwrap_or(Value::Null),
            "json": if small { jj.clone().unwrap_or(Value::Null) } else { Value::Null },
        });
        same(&format!("load[{i}].snap"), &x["snap"], &got);
        assert_eq!(x["snap"]["jsonKeys"], got["jsonKeys"], "load[{i}] key order");
    }
    same("empty", &s["empty"], &MaterialTable::new(None, lcg()).to_json().unwrap_or(Value::Null));
}
