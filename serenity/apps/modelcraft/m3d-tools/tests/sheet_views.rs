//! JS-oracle tests for `cc_m3d_tools::sheet_views` (sheet-views.js at modelcraft-v0.16.0, Node): `frameCamera` on seven
//! cameras (perspective and parallel, fov missing or zero, far away, zero height) and the scene's walk on a model of a
//! group placed twice (one coloured, with a tagged part), for seven scene settings (placements and tags hidden, tags in a
//! different case) and for a callback that stops going inside. Oracle: `node sv.mjs > data/sheet_views_oracle.json`.

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::model::{SceneVis, place};
use cc_m3d::vec::translation;
use cc_m3d_tools::sheet_views::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/sheet_views_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn p3(v: &Value) -> [f64; 3] {
    let a = list(v);
    [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)]
}

#[test]
fn frames() {
    let o = oracle(ORACLE);
    for r in list(&o["frame"]) {
        let c = &r[0];
        let got = frame_camera(
            p3(&c["eye"]),
            p3(&c["target"]),
            c["fov"].as_f64(),
            c["persp"].as_bool(),
            r[1]["cx"].as_f64().unwrap_or(0.0),
            r[1]["cy"].as_f64().unwrap_or(0.0),
            r[2].as_f64().unwrap_or(0.0),
        );
        same(&got, &r[3], &format!("frameCamera {c}"));
    }
}

#[test]
fn walks() {
    let o = oracle(ORACLE);
    let e = || cc_m3d::Error::Type;
    let mut m = Model::new();
    let mut ids = (0.0, 0.0, 0.0, 0.0);
    m.change("s", |m| {
        let a = build_shape(m, "box", "a")?;
        let s = build_shape(m, "sphere", "s")?;
        let g = m.new_def("group", Some("g"));
        let t = |x: f64| translation([x, 0.0, 0.0]);
        let ia = place(m.def_mut(&g).ok_or_else(e)?, &a, &t(1.0));
        let is_ = place(m.def_mut(&g).ok_or_else(e)?, &s, &t(4.0));
        if let Some(i) = m.def_mut(&g).ok_or_else(e)?.insts.get_mut(is_) {
            i.color = Some("#112233".into());
            i.tag = Some("Trees".into());
        }
        let ig = place(m.def_mut("root").ok_or_else(e)?, &g, &t(10.0));
        let ig2 = place(m.def_mut("root").ok_or_else(e)?, &g, &t(20.0));
        if let Some(i) = m.def_mut("root").ok_or_else(e)?.insts.get_mut(ig2) {
            i.color = Some("#ff0000".into());
        }
        m.add_tag("Trees");
        ids = (ia, is_, ig, ig2);
        Ok(())
    })
    .expect("build");
    same(&json!({"ia": ids.0, "is_": ids.1, "ig": ids.2, "ig2": ids.3}), &o["ids"], "ids");
    for r in list(&o["walk"]) {
        let vis = if r[0].is_null() {
            None
        } else {
            Some(SceneVis {
                insts: list(&r[0]["insts"]).iter().map(|p| list(p).iter().filter_map(Value::as_f64).collect()).collect(),
                tags: list(&r[0]["tags"]).iter().filter_map(|t| t.as_str().map(str::to_string)).collect(),
                section: None,
                cuts: true,
            })
        };
        let mut got = Vec::new();
        walk_scene(&m, vis.as_ref(), &mut |d, mm, path, color| {
            got.push(json!([d.id, mm, path, color]));
            true
        });
        same(&Value::Array(got), &r[1], &format!("walk {}", r[0]));
        let mut stopped = Vec::new();
        walk_scene(&m, vis.as_ref(), &mut |d, _, path, _| {
            stopped.push(json!([d.id, path.len()]));
            d.id == "root"
        });
        same(&Value::Array(stopped), &r[2], &format!("walk stop {}", r[0]));
    }
}
