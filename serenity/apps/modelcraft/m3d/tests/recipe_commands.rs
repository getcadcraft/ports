//! JS-oracle tests for `cc_m3d::recipe_commands` (recipe-commands.js at modelcraft-v0.16.0, Node, on a real `Model`):
//! `recipeStart` for the four kinds and three bad ones, `canRecipe` on eight fact sets, then 28 steps on one model of
//! four shapes, a component, a stretched component and two loose faces: `stackedAt`, `makeRecipe` (started, added three
//! times, wrapped from two placements, from one face, from two faces; the refusals: nothing selected, a vertex, a bad
//! kind, a stretched component, a missing placement), a second placement of a stacked component, and `backToOriginal`
//! (how many others still use the recipe, the recipe leaving when none does, the refusals). After each step the whole
//! model is compared: top-level placements, every definition's kind, name, stack, counts, and the instance counts.
//! Refusal texts are catalog text (Node has none), so refusals are compared as refusals.
//! Oracle: `node recipe.mjs > data/recipe_commands_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::def::Dyn;
use cc_m3d::model::place;
use cc_m3d::ops::{Sel, add_polygon, rect_pts};
use cc_m3d::recipe_commands::*;
use cc_m3d::vec::{IDENT, M4, mmul, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/recipe_commands_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn sc(s: f64) -> M4 {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn state(m: &Model) -> Value {
    let root: Vec<Value> = m.root().map(|r| r.insts.iter().map(|(id, i)| json!([id, i.def, i.m.to_vec()])).collect()).unwrap_or_default();
    let defs: Vec<Value> = m
        .defs
        .values()
        .map(|d| {
            let mods = d.mods.as_ref().map_or(Value::Null, |g| json!({"src": g.src, "ops": g.ops}));
            json!([d.id, d.kind, d.name, mods, i32::from(d.dyn_.is_some()), d.insts.len(), d.faces.len()])
        })
        .collect();
    let counts: Vec<Value> = m.instance_counts().iter().map(|(k, v)| json!([k, v])).collect();
    json!({"root": root, "defs": defs, "counts": counts})
}

#[test]
fn starts_and_facts() {
    let o = oracle(ORACLE);
    for r in list(&o["start"]) {
        let got = recipe_start(r[0].as_str().unwrap_or("")).unwrap_or(Value::Null);
        same(&got, &r[1], &format!("recipeStart {}", r[0]));
    }
    for r in list(&o["can"]) {
        let f = &r[0];
        let sel = f["selected"].as_f64().unwrap_or(f64::NAN);
        let dyn_ = !matches!(&f["dyn"], Value::Null | Value::Bool(false)) && f["dyn"].as_f64() != Some(0.0);
        let got = match can_recipe(sel, dyn_) {
            Ok(()) => json!({"ok": true}),
            Err(_) => json!({"ok": false}),
        };
        let mut want = r[1].clone();
        if let Some(w) = want.as_object_mut() {
            if w.contains_key("why") {
                w.remove("why");
            }
        }
        same(&got, &want, &format!("canRecipe {f}"));
    }
}

#[test]
fn steps() {
    let o = oracle(ORACLE);
    let mut m = Model::new();
    let mut ids = serde_json::Map::new();
    let mut faces: Vec<f64> = Vec::new();
    m.change("s", |m| {
        let one = |m: &mut Model, k: &str, shape: &str, x: f64| -> cc_m3d::Res<f64> {
            let d = build_shape(m, shape, k)?;
            let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
            Ok(place(root, &d, &mmul(&translation([x, 0.0, 0.0]), &sc(10.0))))
        };
        ids.insert("g".into(), json!(one(m, "g", "box", 0.0)?));
        ids.insert("c".into(), json!(one(m, "c", "cylinder", 2.0)?));
        ids.insert("k".into(), json!(one(m, "k", "cone", 4.0)?));
        ids.insert("s".into(), json!(one(m, "s", "sphere", 6.0)?));
        let comp = m.new_def("component", Some("Comp"));
        add_polygon(m.def_mut(&comp).ok_or(cc_m3d::Error::Type)?, &rect_pts([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0), None)?;
        ids.insert("comp".into(), json!(place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &comp, &IDENT)));
        let dy = m.new_def("component", Some("Dyn"));
        let d = m.def_mut(&dy).ok_or(cc_m3d::Error::Type)?;
        add_polygon(d, &rect_pts([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 1.0), None)?;
        d.dyn_ = Some(Dyn { src: comp.clone(), size: vec![1.0, 1.0, 1.0], values: None });
        ids.insert("dyn".into(), json!(place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &dy, &IDENT)));
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        add_polygon(root, &rect_pts([-9.0, -9.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 2.0), None)?;
        add_polygon(root, &rect_pts([-5.0, -9.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 2.0), None)?;
        faces = root.faces.keys().collect();
        Ok(())
    })
    .expect("model");
    for k in ["g", "c", "k", "s", "comp", "dyn"] {
        same(&ids[k], &o["ids"][k], &format!("id {k}"));
    }
    same(&json!(faces), &o["ids"]["faces"], "faces");
    let sel_of = |v: &Value| -> Vec<Sel> {
        list(v).iter().map(|s| Sel { t: s["t"].as_str().unwrap_or("").to_string(), id: s["id"].as_f64().unwrap_or(f64::NAN) }).collect()
    };
    for st in list(&o["steps"]) {
        let (label, args) = (st[0].as_str().unwrap_or(""), &st[1]);
        let got = match label {
            "stackedAt" => {
                let g = ids["g"].as_f64().unwrap_or(0.0);
                let c = ids["c"].as_f64().unwrap_or(0.0);
                let s = |t: &str, id: f64| Sel { t: t.into(), id };
                let one = stacked_at(&m, "root", &[s("i", g)]);
                if args == "none" {
                    json!({"r": one})
                } else {
                    json!({"r": one, "two": stacked_at(&m, "root", &[s("i", g), s("i", c)]), "face": stacked_at(&m, "root", &[s("f", faces[0])]), "none": stacked_at(&m, "root", &[])})
                }
            }
            "make" => {
                let sel = sel_of(&args["sel"]);
                let kind = args["kind"].as_str().unwrap_or("");
                let mut res = None;
                let ch = m.change("make", |m| {
                    res = Some(make_recipe(m, "root", &sel, kind));
                    Ok(())
                });
                assert!(ch.is_ok());
                match res {
                    Some(Ok(r)) => {
                        json!({"iid": r.iid, "def": r.def, "how": match r.how { How::Wrapped => "wrapped", How::Started => "started", How::Added => "added" }})
                    }
                    _ => json!({"error": "refused"}),
                }
            }
            "twin" => {
                let g = ids["g"].as_f64().unwrap_or(0.0);
                let def = m.defs.get("root").and_then(|r| r.insts.get(g)).map(|i| i.def.clone()).unwrap_or_default();
                let root = m.def_mut("root").expect("root");
                place(root, &def, &translation([20.0, 0.0, 0.0]));
                json!({"def": Value::Null})
            }
            _ => {
                let iid = args["iid"].as_f64().unwrap_or(f64::NAN);
                let mut res = None;
                let ch = m.change("back", |m| {
                    res = Some(back_to_original(m, "root", iid));
                    Ok(())
                });
                assert!(ch.is_ok());
                match res {
                    Some(Ok((i, src, others))) => json!({"iid": i, "src": src, "others": others}),
                    _ => json!({"error": "refused"}),
                }
            }
        };
        let mut want = st[2].clone();
        if want.get("error").is_some() {
            want = json!({"error": "refused"});
        }
        if label == "twin" {
            want = json!({"def": Value::Null});
        }
        same(&got, &want, &format!("{label} {args}"));
        same(&state(&m), &st[3], &format!("state after {label} {args}"));
    }
}
