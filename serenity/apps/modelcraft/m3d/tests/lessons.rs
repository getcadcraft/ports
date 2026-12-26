//! JS-oracle tests for `cc_m3d::lessons_data` (lessons-data.js at modelcraft-v0.16.0, Node, on real `Model`s):
//! `holeFacts` on eight models (empty, boxes, an open face, a flat leftover, a shape drawn on a face, a pocket, a tunnel
//! right through, a hidden placement), `modelLessons` with `t` = the key (the whole lesson structure), and the probes
//! on four fact sets (JS truthiness, a throwing `guideFacts`).
//! Oracle: `node holes.mjs > data/lessons_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::firstmodel::Facts;
use cc_m3d::lessons_data::*;
use cc_m3d::model::place;
use cc_m3d::ops::{add_polygon, push_pull, rect_pts};
use cc_m3d::vec::IDENT;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/lessons_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
type Build = fn(&mut Model) -> cc_m3d::Res<()>;

fn slab(m: &mut Model, name: &str, w: f64, h: f64) -> cc_m3d::Res<String> {
    let d = m.new_def("group", Some(name));
    let def = m.def_mut(&d).ok_or(cc_m3d::Error::Type)?;
    add_polygon(def, &rect_pts([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], w, w), None)?;
    let f0 = def.faces.first_key().ok_or(cc_m3d::Error::Type)?;
    push_pull(def, f0, h);
    place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &IDENT);
    Ok(d)
}
fn draw(m: &mut Model, d: &str) -> cc_m3d::Res<Vec<f64>> {
    let def = m.def_mut(d).ok_or(cc_m3d::Error::Type)?;
    add_polygon(def, &rect_pts([1.0, 1.0, 2.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 2.0), None)?;
    let def = m.def(d).ok_or(cc_m3d::Error::Type)?;
    Ok(def
        .faces
        .iter()
        .filter(|(_, f)| {
            f.loops.len() == 1
                && def.verts.get(f.loops[0][0]).is_some_and(|p| p[2] > 1.9)
                && f.loops[0]
                    .iter()
                    .all(|v| def.verts.get(*v).is_some_and(|p| (0.99..=3.01).contains(&p[0]) && (0.99..=3.01).contains(&p[1])))
        })
        .map(|(id, _)| id)
        .collect())
}

fn cases() -> Vec<(&'static str, Model)> {
    let table: Vec<(&'static str, Build)> = vec![
        ("empty", |_| Ok(())),
        ("box", |m| {
            build_shape(m, "box", "b")?;
            let d = build_shape(m, "box", "b2")?;
            place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &IDENT);
            Ok(())
        }),
        ("open", |m| {
            let d = m.new_def("group", Some("o"));
            add_polygon(m.def_mut(&d).ok_or(cc_m3d::Error::Type)?, &rect_pts([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.0, 2.0), None)?;
            place(m.def_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &IDENT);
            Ok(())
        }),
        ("flat", |m| slab(m, "s", 4.0, 1e-7).map(|_| ())),
        ("drawn", |m| {
            let d = slab(m, "s", 4.0, 2.0)?;
            draw(m, &d).map(|_| ())
        }),
        ("pocket", |m| {
            let d = slab(m, "s", 4.0, 2.0)?;
            let inner = draw(m, &d)?;
            push_pull(m.def_mut(&d).ok_or(cc_m3d::Error::Type)?, inner[0], -1.0);
            Ok(())
        }),
        ("tunnel", |m| {
            let d = slab(m, "s", 4.0, 2.0)?;
            let inner = draw(m, &d)?;
            push_pull(m.def_mut(&d).ok_or(cc_m3d::Error::Type)?, inner[0], -2.0);
            Ok(())
        }),
        ("hiddenTag", |m| {
            let d = slab(m, "s", 4.0, 2.0)?;
            draw(m, &d)?;
            let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
            let id = root.insts.first_key().ok_or(cc_m3d::Error::Type)?;
            if let Some(i) = root.insts.get_mut(id) {
                i.hidden = true;
            }
            Ok(())
        }),
    ];
    table
        .into_iter()
        .map(|(k, f)| {
            let mut m = Model::new();
            m.change(k, |m| f(m)).expect("build");
            (k, m)
        })
        .collect()
}

#[test]
fn holes() {
    let o = oracle(ORACLE);
    let all = cases();
    for (r, (k, m)) in list(&o["hole"]).iter().zip(&all) {
        assert_eq!(r[0], json!(k));
        let h = hole_facts(m);
        same(&json!({"inner": h.inner, "through": h.through}), &r[1], &format!("holeFacts {k}"));
    }
}

#[test]
fn lessons_and_probes() {
    let o = oracle(ORACLE);
    let got = model_lessons(&|k| k.to_string());
    same(&Value::Array(got), &o["lessons"], "modelLessons");
    let all = cases();
    let tunnel = &all.iter().find(|c| c.0 == "tunnel").expect("tunnel").1;
    let drawn = &all.iter().find(|c| c.0 == "drawn").expect("drawn").1;
    let truthy = |v: &Value| !matches!(v, Value::Null | Value::Bool(false)) && v.as_f64() != Some(0.0);
    for r in list(&o["probes"]) {
        let (facts, model) = match &r[0] {
            Value::String(_) => (None, drawn),
            f => (
                Some(Facts {
                    face: truthy(&f["face"]),
                    solid: truthy(&f["solid"]),
                    group: truthy(&f["group"]),
                    print: truthy(&f["print"]),
                }),
                tunnel,
            ),
        };
        let hole = || hole_facts(model);
        let want = r[1].as_object().cloned().unwrap_or_default();
        for (name, w) in want {
            assert_eq!(json!(lesson_probe(&name, facts.as_ref(), &hole)), w, "probe {name} for {}", r[0]);
        }
    }
}
