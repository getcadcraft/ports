//! `cc_m3d_tools::infer_more` (infer.js of 0.17.0: pickSoftEdge, softEdgesIn, pickWindow with an allow list, vertexSel,
//! dimTextBox / setDimTextSize, leadPart, localOfMesh) against the JS under Node: `node inf.mjs` (a box with a soft and a
//! hidden edge and a component placed beside it, through the real Camera) and `node infm.mjs` (mesh definitions through
//! sceneOf) write `data/infer_more_oracle.json`. Numbers compare to 1e-9 (relative).

use cc_m3d::mesh_primitives::{PrimOpts, make_primitive};
use cc_m3d::mesh_ws::{FL_HIDE, FL_SHARP};
use cc_m3d::model::place;
use cc_m3d::ops::{add_polygon, push_pull};
use cc_m3d::vec::{IDENT, M4};
use cc_m3d::{Model, def::Def};
use cc_m3d_tools::camera::Camera;
use cc_m3d_tools::infer::Rect;
use cc_m3d_tools::infer_more::*;
use cc_m3d_tools::scene::{LocalCache, Scene, local_of};
use serde_json::Value;

const ORACLE: &str = include_str!("data/infer_more_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap_or(Value::Null)
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn near(a: f64, b: f64, at: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{at}: {a} vs {b}");
}
fn tr(x: f64, y: f64, z: f64) -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}
fn cam() -> Camera {
    let mut c = Camera::new();
    c.set_size(800.0, 600.0);
    c
}
fn rect(v: &Value) -> Rect {
    Rect { x0: f(&v["x0"]), y0: f(&v["y0"]), x1: f(&v["x1"]), y1: f(&v["y1"]) }
}
fn model() -> Model {
    let mut m = Model::new();
    let comp = m.new_def("component", Some("Post"));
    if let Some(d) = m.defs.get_mut("root") {
        let _ = add_polygon(d, &[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]], None);
        let fid = d.faces.keys().next().unwrap_or(f64::NAN);
        push_pull(d, fid, 1.5);
        let eids: Vec<f64> = d.edges.keys().collect();
        if let Some(e) = d.edges.get_mut(eids[0]) {
            e.soft = true;
        }
        if let Some(e) = d.edges.get_mut(eids[5]) {
            e.hidden = true;
        }
    }
    if let Some(d) = m.defs.get_mut(&comp) {
        let _ = add_polygon(d, &[[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.5, 0.5, 0.0], [0.0, 0.5, 0.0]], None);
        let fid = d.faces.keys().next().unwrap_or(f64::NAN);
        push_pull(d, fid, 1.0);
    }
    if let Some(d) = m.defs.get_mut("root") {
        place(d, &comp, &tr(3.0, 0.5, 0.0));
    }
    m
}
fn sel(s: &cc_m3d::ops::Sel) -> Value {
    serde_json::json!({ "t": s.t, "id": s.id })
}
fn picked(p: &Picked) -> Value {
    match p {
        Picked::Sel(s) => sel(s),
        Picked::Vertex(v) => serde_json::json!({ "t": "v", "id": v.id, "p": v.p }),
    }
}
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => near(f(&Value::Number(x.clone())), f(&Value::Number(y.clone())), at),
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: keys {x:?} {y:?}");
            for (k, v) in x {
                same(v, y.get(k).unwrap_or(&Value::Null), &format!("{at}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

#[test]
fn soft_edges_are_picked_and_window_selected_like_the_javascript() {
    let (o, m, c) = (oracle(), model(), cam());
    let sc = Scene::of(&m, &mut LocalCache::new());
    let root: &Def = m.defs.get("root").unwrap_or_else(|| unreachable!());
    for e in o["soft"].as_array().cloned().unwrap_or_default() {
        let got = pick_soft_edge(&sc, &c, f(&e["x"]), f(&e["y"]), root, &IDENT, &[], 12.0);
        same(&got.as_ref().map_or(Value::Null, sel), &e["r"], &format!("pick {} {}", e["x"], e["y"]));
    }
    assert!(o["soft"].as_array().is_some_and(|a| a.iter().any(|e| !e["r"].is_null())));
    for e in o["softWin"].as_array().cloned().unwrap_or_default() {
        let got: Vec<Value> =
            soft_edges_in(&c, rect(&e["rect"]), e["c"].as_bool().unwrap_or(false), root, &IDENT).iter().map(sel).collect();
        same(&Value::Array(got), &e["r"], "soft window");
    }
}

#[test]
fn windows_with_an_allow_list_match_the_javascript() {
    let (o, m, c) = (oracle(), model(), cam());
    let sc = Scene::of(&m, &mut LocalCache::new());
    let wins = o["win"].as_array().cloned().unwrap_or_default();
    assert!(wins.iter().any(|e| e["r"].as_array().is_some_and(|a| a.len() > 3)));
    let mut order_differs = 0;
    for e in wins {
        let allow: Option<Vec<String>> = e["allow"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect());
        let al: Option<Vec<&str>> = allow.as_ref().map(|a| a.iter().map(String::as_str).collect());
        let got: Vec<Value> =
            pick_window_all(&sc, &c, rect(&e["rect"]), e["c"].as_bool().unwrap_or(false), &[], al.as_deref()).iter().map(picked).collect();
        // the JS asks for corners only when `allow` has "v" (the unfiltered call has none)
        let want: Vec<Value> = e["r"].as_array().cloned().unwrap_or_default();
        let key = |v: &Value| {
            format!("{}{}", v["t"].as_str().unwrap_or("?"), v["id"].as_str().map_or_else(|| f(&v["id"]).to_string(), String::from))
        };
        let mut a: Vec<String> = got.iter().map(key).collect();
        let mut b: Vec<String> = want.iter().map(key).collect();
        a.sort();
        b.sort();
        if a != b {
            panic!("window {} k{}:\n got {a:?}\nwant {b:?}", e["rect"], e["k"]);
        }
        order_differs += usize::from(got.iter().map(key).collect::<Vec<_>>() != want.iter().map(key).collect::<Vec<_>>());
    }
    // the JS finds them through trees, in tree order: the same items, in another order
    assert!(order_differs <= 32);
}

#[test]
fn corner_names_text_boxes_and_leaders_match_the_javascript() {
    let o = oracle();
    for e in o["vsel"].as_array().cloned().unwrap_or_default() {
        let q = e["q"].as_array().map(|a| [f(&a[0]), f(&a[1]), f(&a[2])]).unwrap_or([0.0; 3]);
        assert_eq!(vertex_sel(q).id, e["r"]["id"].as_str().unwrap_or("?"), "{q:?}");
    }
    for (px, e) in o["text"].as_object().cloned().unwrap_or_default() {
        set_dim_text_size(px.parse().unwrap_or(f64::NAN));
        near(dim_text_size(), f(&e["size"]), &format!("size {px}"));
        for (m, text, k) in [([100.0, 50.0], "hello", "box"), ([10.0, 20.0], "Ø ünï", "box2")] {
            let (x, y, w, h) = dim_text_box(&m, text);
            let want = &e[k];
            for (g, w) in [x, y, w, h].iter().zip(["x", "y", "w", "h"]) {
                near(*g, f(&want[w]), &format!("{px} {k} {w}"));
            }
        }
    }
    set_dim_text_size(18.0);
    for e in o["lead"].as_array().cloned().unwrap_or_default() {
        let pt = |v: &Value| v.as_array().map(|a| [f(&a[0]), f(&a[1])]);
        let l = LeadLayout { a: pt(&e["l"]["A"]), m: pt(&e["l"]["M"]), text: e["l"]["text"].as_str().unwrap_or("").into() };
        assert_eq!(lead_part(&l, f(&e["x"]), f(&e["y"]), f(&e["r"])).map(String::from), e["v"].as_str().map(String::from), "lead {e}");
    }
    let l = LeadLayout { a: Some([10.0, 10.0]), ..Default::default() };
    assert_eq!(lead_part(&l, 16.0, 10.0, 8.0), o["leadDefault"].as_str());
}

#[test]
fn mesh_definitions_have_the_javascripts_faces_and_edges() {
    let o = oracle();
    let want = o["mesh"].as_array().cloned().unwrap_or_default();
    assert_eq!(want.len(), 5);
    for (i, (kind, hide, sharp)) in
        [("cube", -1, -1), ("cube", 2, -1), ("plane", -1, -1), ("cube", -1, 3), ("cylinder", -1, -1)].iter().enumerate()
    {
        let mut mesh = make_primitive(kind, &PrimOpts { size: Some(1.0), ..Default::default() }).unwrap_or_else(|_| unreachable!());
        if *hide >= 0 {
            mesh.set_face_flag(*hide, FL_HIDE, true);
        }
        if *sharp >= 0 {
            mesh.or_half_edge_flag(*sharp, FL_SHARP);
        }
        let mut m = Model::new();
        let id = m.new_mesh_def(mesh, Some(kind));
        let d = m.defs.get(&id).unwrap_or_else(|| unreachable!());
        let l = local_of_mesh(d).unwrap_or_else(|| unreachable!());
        let w = &want[i];
        let wf = w["faces"].as_array().cloned().unwrap_or_default();
        assert_eq!(l.faces.len(), wf.len(), "{kind} {i} faces");
        for (g, e) in l.faces.iter().zip(&wf) {
            near(g.id, f(&e["id"]), "face id");
            same(&serde_json::json!(g.tris), &e["tris"], &format!("{kind} {i} tris"));
            same(&serde_json::json!(g.n), &e["n"], "face n");
            same(&serde_json::json!(g.p), &e["P"], "face P");
        }
        let we = w["edges"].as_array().cloned().unwrap_or_default();
        assert_eq!(l.edges.len(), we.len(), "{kind} {i} edges");
        for (g, e) in l.edges.iter().zip(&we) {
            near(g.id, f(&e["id"]), "edge id");
            same(&serde_json::json!(g.a), &e["a"], "edge a");
            same(&serde_json::json!(g.b), &e["b"], "edge b");
            assert_eq!(g.soft, e["soft"].as_bool().unwrap_or(true));
        }
        same(&serde_json::json!(l.tri), &w["tri"], &format!("{kind} {i} tri"));
        same(&serde_json::json!(l.tri_face), &w["triFace"], "triFace");
        // the plain definition's own `local_of` leaves a mesh definition empty: the mesh is what this is for
        assert!(local_of(d).faces.is_empty());
    }
}

#[test]
fn warming_stops_when_there_is_no_time() {
    let m = model();
    let mut cache = LocalCache::new();
    let mut calls = 0;
    assert!(!warm_scene(&m, &mut cache, &mut || {
        calls += 1;
        calls <= 1
    }));
    assert!(warm_scene(&m, &mut cache, &mut || true));
    let mut none = 0;
    assert!(warm_scene(&m, &mut cache, &mut || {
        none += 1;
        false
    }));
    assert_eq!(none, 0);
}
