//! `anim_graph::{drag_key, drag_handle}` (anim/graph.js), `anim_rig_view::{bones_on_screen, key_or_pose}` (anim/rig-view.js)
//! of 0.17.0 against the JS under Node: `node rv.mjs` (the two rig-view functions are cut out of the file unchanged, as it
//! imports the page's tools) writes `data/anim_view_oracle.json`. Numbers compare to 1e-9 (relative).

use cc_m3d::anim_doc::OMap;
use cc_m3d::anim_graph::{drag_handle, drag_key};
use cc_m3d::anim_rig_view::{bones_on_screen, key_or_pose};
use cc_m3d::{Model, model::place};
use serde_json::Value;

const ORACLE: &str = include_str!("data/anim_view_oracle.json");

fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{at}: keys");
            for k in kx {
                same(&x[k], &y[k], &format!("{at}.{k}"));
            }
        }
        (Value::Null, Value::Number(n)) | (Value::Number(n), Value::Null) => {
            assert!(n.as_f64().is_none_or(|v| !v.is_finite()), "{at}: null vs {n}");
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap_or(Value::Null)
}
fn tr(x: f64, y: f64, z: f64) -> [f64; 16] {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}

#[test]
fn dragged_keys_and_handles_match_the_javascript() {
    let o = oracle();
    let g = &o["g"];
    let keys = [
        (0usize, 1usize, 0.5, 9.0),
        (1, 1, 1.0, 9.0),
        (1, 2, 2.5, -3.0),
        (2, 0, -2.0, 1.0),
        (1, 1, 1.0004, 5.0),
        (7, 0, 1.0, 1.0),
        (1, 1, 1.2345, 3.0),
    ];
    let want = o["drags"]["key"].as_array().cloned().unwrap_or_default();
    assert_eq!(want.len(), keys.len());
    for (j, ((i, comp, t, v), w)) in keys.iter().zip(&want).enumerate() {
        same(&drag_key(g, "p0", *i, *comp, *t, *v), w, &format!("key {j}"));
    }
    same(&drag_key(g, "p5", 0, 0, 1.0, 1.0), &o["drags"]["keyNoTrack"], "no track");
    let hs = [("l", 0.3, 7.0), ("r", 1.8, 2.0), ("l", 2.0, 1.0), ("r", 0.5, 1.0)];
    let want = o["drags"]["handle"].as_array().cloned().unwrap_or_default();
    for (j, ((side, t, v), w)) in hs.iter().zip(&want).enumerate() {
        same(&drag_handle(g, "p0", 1, j % 3, side, *t, *v), w, &format!("handle {j}"));
    }
}

#[test]
fn bones_on_screen_and_key_or_pose_match_the_javascript() {
    let o = oracle();
    let mut m = Model::new();
    let mesh = m.new_def("component", Some("Arm"));
    if let Some(d) = m.defs.get_mut("root") {
        place(d, &mesh, &tr(0.0, 0.0, 0.0));
        place(d, &mesh, &tr(5.0, 0.0, 0.0));
    }
    let mut vals: OMap<Vec<f64>> = OMap::new();
    for e in o["vals"].as_array().cloned().unwrap_or_default() {
        let v: Vec<f64> = e[1].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
        vals.set(e[0].as_str().unwrap_or(""), v);
    }
    let project = |p: [f64; 3]| if p[0] > 100.0 { None } else { Some([p[0] * 10.0 + 100.0, 300.0 - p[2] * 10.0]) };
    let got = bones_on_screen(&m, &o["anim"], &vals, &project, None);
    let want = o["on"].as_array().cloned().unwrap_or_default();
    assert_eq!(got.len(), want.len());
    assert!(!want.is_empty());
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(Some(g.bone.rig.as_str()), w["rig"].as_str());
        assert_eq!(Some(g.bone.bone.as_str()), w["bone"].as_str());
        same(&serde_json::json!(g.bone.a), &w["a"], "a");
        same(&serde_json::json!(g.bone.b), &w["b"], "b");
        same(&serde_json::json!(g.path), &w["path"], "path");
    }
    let rid = o["rid"].as_str().unwrap_or("");
    let a = &o["anim"];
    let tracked = cc_m3d::anim_doc::set_prop_key(
        a,
        &Value::String(format!("bone:{rid}/b1")),
        &Value::String("rotation".into()),
        0.0,
        &serde_json::json!([0, 0, 0]),
        &Value::Null,
        &Value::Null,
        &Value::Null,
    );
    let p1 = serde_json::json!({ "location": [0, 0, 0], "rotation": [1, 2, 3], "scale": [1, 1, 1] });
    let p2 = serde_json::json!({ "location": [0, 0, 1], "rotation": [5, 6, 7], "scale": [1, 2, 1] });
    same(&key_or_pose(&tracked, 1.5, false, rid, "b1", &p1), &o["poses"]["tracked"], "tracked");
    same(&key_or_pose(a, 2.0, true, rid, "b2", &p2), &o["poses"]["auto"], "auto");
    same(&key_or_pose(a, 2.0, false, rid, "b2", &p2), &o["poses"]["plain"], "plain");
}
