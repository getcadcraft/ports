//! drawing-tangent.js (0.17.0) against the JS: `node tests/oracle_js/drawing_tangent.mjs <partcraft-0.17.0>/app > tests/data/drawing_tangent_oracle.json`.
//! One case is left to the JS alone: a `perBody` entry that is `null` makes `asksTangent` throw there and answer `false` here.

mod p1common;

use cc_part::drawing::{DMesh, mesh_edges};
use cc_part::drawing_tangent as dt;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_tangent_oracle.json");

fn threw(v: &Value) -> bool {
    v.get("threw").is_some()
}
fn arr(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
fn seg6(v: &Value) -> [f64; 6] {
    let a = arr(v);
    [a[0], a[1], a[2], a[3], a[4], a[5]]
}
fn seg4(v: &Value) -> [f64; 4] {
    let a = arr(v);
    [a[0], a[1], a[2], a[3]]
}
fn out_seg(s: &dt::Seg3) -> Value {
    json!({"p": s.p, "body": s.body})
}

#[test]
fn drawing_tangent_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    same(&root["consts"]["modes"], &json!(dt::TANGENT_MODES), "modes", &mut bad);
    same(&root["consts"]["phantom"], &json!(dt::PHANTOM), "phantom", &mut bad);
    same(&root["consts"]["width"], &json!(dt::TANGENT_WIDTH), "width", &mut bad);
    for (i, c) in root["mode"].as_array().unwrap().iter().enumerate() {
        let d = if c["undef"].as_bool() == Some(true) || c["d"].is_null() { None } else { Some(&c["d"]) };
        let (id, body) = (c["id"].as_str().unwrap(), c["body"].as_str());
        let tag = format!("mode[{i}] {} {id} {body:?}", c["d"]);
        if !threw(&c["mode"]) {
            same(&c["mode"]["r"], &dt::tangent_mode(d, id, body), &tag, &mut bad);
        }
        if !threw(&c["hidden"]) {
            same(&c["hidden"]["r"], &json!(dt::hidden_edges_on(d, id, body)), &format!("{tag} hidden"), &mut bad);
        }
    }
    for (i, c) in root["asks"].as_array().unwrap().iter().enumerate() {
        let d = if c["undef"].as_bool() == Some(true) || c["d"].is_null() { None } else { Some(&c["d"]) };
        if !threw(&c["perBody"]) {
            same(&c["perBody"]["r"], &json!(dt::asks_per_body(d)), &format!("asksPerBody[{i}] {}", c["d"]), &mut bad);
        }
        if !threw(&c["tangent"]) {
            same(&c["tangent"]["r"], &json!(dt::asks_tangent(d)), &format!("asksTangent[{i}] {}", c["d"]), &mut bad);
        }
    }
    for (i, c) in root["tangent"].as_array().unwrap().iter().enumerate() {
        let m = &root["meshes"][c["mesh"].as_str().unwrap()];
        let mesh = DMesh { positions: arr(&m["positions"]), indices: arr(&m["indices"]).iter().map(|x| *x as u32).collect() };
        let tri_face: Option<Vec<i32>> = m.get("triFace").filter(|f| !f.is_null()).map(|f| arr(f).iter().map(|x| *x as i32).collect());
        let (edges, _) = mesh_edges(&mesh);
        same(&json!(c["edges"]), &json!(edges.len()), &format!("tangent[{i}] edges"), &mut bad);
        let owner: Option<Box<dyn Fn(usize) -> Option<Value>>> = match c["owner"].as_u64().unwrap() {
            1 => Some(Box::new(|t| Some(json!(if t % 2 == 1 { "b1" } else { "b2" })))),
            2 => Some(Box::new(|t| if t < 4 { None } else { Some(json!(t)) })),
            _ => None,
        };
        let got = dt::tangent_segments(&mesh, tri_face.as_deref(), &edges, owner.as_deref());
        same(
            &c["r"],
            &Value::Array(got.iter().map(out_seg).collect()),
            &format!("tangent[{i}] {} owner {}", c["mesh"], c["owner"]),
            &mut bad,
        );
    }
    for (i, c) in root["clip"].as_array().unwrap().iter().enumerate() {
        let segs: Vec<dt::Seg3> = c["segs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| dt::Seg3 { p: seg6(&s["p"]), body: Some(s["body"].clone()).filter(|b| !b.is_null()) })
            .collect();
        let n = arr(&c["n"]);
        let got = dt::clip_segments(&segs, [n[0], n[1], n[2]], c["d"].as_f64().unwrap());
        same(&c["r"], &Value::Array(got.iter().map(out_seg).collect()), &format!("clip[{i}] {} {}", c["n"], c["d"]), &mut bad);
    }
    for (i, c) in root["chain"].as_array().unwrap().iter().enumerate() {
        let segs: Vec<[f64; 4]> = c["segs"].as_array().unwrap().iter().map(seg4).collect();
        let got = dt::chain_segments(&segs, c["tol"].as_f64().unwrap_or(1e-4));
        same(&c["r"], &json!(got), &format!("chain[{i}] {} {}", c["name"], c["tol"]), &mut bad);
        let p = &root["poly"][i];
        same(&p["r"], &json!(dt::polylines(&got)), &format!("poly[{i}] {}", c["name"]), &mut bad);
        same(&p["raw"], &json!(dt::polylines(&segs)), &format!("poly raw[{i}] {}", c["name"]), &mut bad);
    }
    report("drawing_tangent", &bad);
}
