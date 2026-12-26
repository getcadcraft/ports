//! JS-oracle tests for `cc_m3d::firstmodel` (firstmodel.js at modelcraft-v0.16.0, Node, on real `Model`s built from
//! faces): `shells` of every definition, `guideFacts` and `guideStep` for nine models (empty, one face, a box at the
//! top, in a group, two boxes, a flat leftover under 1e-12 m³, an open piece, a nested component, a hidden group),
//! each with `ready` false and true. Mesh definitions are not covered by the oracle.
//! Oracle: `node first.mjs > data/firstmodel_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::firstmodel::*;
use cc_m3d::model::place;
use cc_m3d::ops::{add_polygon, push_pull};
use cc_m3d::vec::{ident, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/firstmodel_oracle.json");

fn boxed(d: &mut cc_m3d::Def, x: f64, s: f64, h: f64) {
    add_polygon(d, &[[x, 0.0, 0.0], [x + s, 0.0, 0.0], [x + s, s, 0.0], [x, s, 0.0]], None).expect("polygon");
    let f = d.faces.keys().last().expect("face");
    push_pull(d, f, h);
}
fn group(m: &mut Model, name: &str, f: impl FnOnce(&mut cc_m3d::Def)) -> String {
    let id = m.new_def("group", Some(name));
    if let Some(d) = m.defs.get_mut(&id) {
        f(d);
    }
    id
}
fn build(name: &str) -> Model {
    let mut m = Model::new();
    m.change("x", |m| {
        match name {
            "empty" => {}
            "face" => {
                let r = m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?;
                add_polygon(r, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], None)?;
            }
            "rootBox" => boxed(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, 0.0, 1.0, 1.0),
            "grouped" | "hiddenTag" => {
                let g = group(m, "G", |d| boxed(d, 0.0, 1.0, 1.0));
                let r = m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?;
                let id = place(r, &g, &if name == "grouped" { translation([0.0; 3]) } else { ident() });
                if name == "hiddenTag" {
                    if let Some(i) = r.insts.get_mut(id) {
                        i.hidden = true;
                    }
                }
            }
            "twoBoxes" => {
                let g = group(m, "G", |d| {
                    boxed(d, 0.0, 1.0, 1.0);
                    boxed(d, 3.0, 2.0, 0.5);
                });
                place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &g, &ident());
            }
            "tiny" => {
                let g = group(m, "G", |d| boxed(d, 0.0, 0.00005, 0.0001));
                place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &g, &ident());
            }
            "open" => {
                let g = group(m, "G", |d| {
                    add_polygon(d, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], None).expect("a");
                    add_polygon(d, &[[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]], None).expect("b");
                });
                place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &g, &ident());
            }
            _ => {
                let g = m.new_def("group", Some("G"));
                let h = m.new_def("component", Some("H"));
                boxed(m.defs.get_mut(&h).ok_or(cc_m3d::Error::Type)?, 0.0, 1.0, 1.0);
                place(m.defs.get_mut(&g).ok_or(cc_m3d::Error::Type)?, &h, &ident());
                place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &g, &translation([5.0, 5.0, 5.0]));
            }
        }
        Ok(())
    })
    .expect("build");
    m
}
fn shells_json(m: &Model) -> Value {
    Value::Array(
        m.defs
            .values()
            .map(|d| {
                json!([
                    d.id,
                    shells(d).iter().map(|s| json!({"faces": s.faces, "closed": s.closed, "volume": s.volume})).collect::<Vec<_>>()
                ])
            })
            .collect(),
    )
}

#[test]
fn guide() {
    let o = oracle(ORACLE);
    let cases = o.as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 9);
    for c in cases {
        let name = c["name"].as_str().unwrap_or("");
        let m = build(name);
        let got = shells_json(&m);
        let want: Vec<Value> = c["shells"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .zip(got.as_array().cloned().unwrap_or_default())
            .map(|(w, g)| json!([g[0], w[1]]))
            .collect();
        same(&got, &Value::Array(want), &format!("shells {name}"));
        for fc in c["facts"].as_array().cloned().unwrap_or_default() {
            let ready = fc["ready"].as_bool().unwrap_or(false);
            let f = guide_facts(&m, ready);
            assert_eq!(json!({"face": f.face, "solid": f.solid, "group": f.group, "print": f.print}), fc["f"], "{name} facts");
            assert_eq!(guide_step(&m, ready) as f64, fc["step"].as_f64().unwrap_or(-1.0), "{name} step");
        }
    }
}
