//! JS-oracle tests for `cc_m3d::smlib_index` (the helpers of kernel-smlib/index.js of the 0.17.0 tree: `capsOf`, `tidy`,
//! `isNum`, `isVec`, `along3`, `nurbsAt`, `seated`, `exactCircle`, `meshCheck`, `tangentChain`, and the constants). Expected
//! values are the Node output in `data/smlib_index_oracle.json`, made with
//!   node oracle_index.mjs > tests/data/smlib_index_oracle.json
//! (the script imports a copy of `index.js` with its private helpers exported; `seated` is run on the round offset of a
//! box with its corners nudged by 1e-7, `exactCircle` on rational circle arcs with fitting noise). Floats to 1e-9.

mod smlib_support;

use cc_m3d::smlib_index::*;
use cc_m3d::smlib_topo::{Curve, Edge, Face, Topo, V3};
use serde_json::{Value, json};
use smlib_support::*;

const ORACLE: &str = include_str!("data/smlib_index_oracle.json");

fn edge_json(e: &Edge) -> Value {
    let mut v = e.to_json();
    if let Value::Object(m) = &mut v {
        m.insert("faces".into(), json!(e.faces));
    }
    v
}

#[test]
fn constants_and_capability_table() {
    let o = parse(ORACLE);
    assert_eq!(o["consts"]["CONTRACT"], json!(CONTRACT));
    assert_eq!(o["consts"]["VERSION"], json!(VERSION));
    assert_same("MEASURE_ACCURACY", &o["consts"]["MEASURE_ACCURACY"], &json!(MEASURE_ACCURACY));
    assert_same("TESS_ANGLE", &o["consts"]["TESS_ANGLE"], &json!(TESS_ANGLE));
    assert_same("MEASURE_AGREE", &o["consts"]["MEASURE_AGREE"], &json!(MEASURE_AGREE));
    for c in o["caps"].as_array().unwrap() {
        let i = &c["in"];
        let got = caps_of(i[0].as_bool().unwrap(), i[1].as_bool().unwrap(), i[2].as_bool().unwrap());
        assert_eq!(c["caps"], got, "caps_of {i}");
    }
    assert_eq!(op_number("union"), Some(0));
    assert_eq!(op_number("subtract"), Some(1));
    assert_eq!(op_number("intersect"), Some(2));
    assert_eq!(op_number("xor"), None);
    assert_eq!(KernelError::bad("load").code, "krn.err.args");
    assert_eq!(KernelError::unsupported("fromStep").vars["cap"], "fromStep");
}

#[test]
fn small_helpers() {
    let o = parse(ORACLE);
    for c in o["tidy"].as_array().unwrap() {
        assert_same("tidy", &c["out"], &tidy(&c["in"]));
    }
    for c in o["isNum"].as_array().unwrap() {
        // a non-finite number is written as its name by the script: not a number
        assert_eq!(c["out"], json!(is_num(&c["in"])), "isNum {}", c["in"]);
    }
    for c in o["isVec"].as_array().unwrap() {
        assert_eq!(c["out"], json!(is_vec(&c["in"])), "isVec {}", c["in"]);
    }
    for c in o["along3"].as_array().unwrap() {
        let i = &c["in"];
        let v = |k: usize| -> V3 { [i[k][0].as_f64().unwrap(), i[k][1].as_f64().unwrap(), i[k][2].as_f64().unwrap()] };
        assert_same("along3", &c["out"], &json!(along3(v(0), v(1), i[2].as_f64().unwrap())));
    }
    for c in o["nurbsAt"].as_array().unwrap() {
        let curve = Curve::from_json(&c["c"]);
        let us = [0.0, 0.1, 0.5, 0.77, 1.0, 1.2, -0.2];
        let got: Vec<V3> = us.iter().map(|u| nurbs_at(&curve, *u)).collect();
        assert_same("nurbsAt", &c["pts"], &json!(got));
    }
}

#[test]
fn seated_puts_corners_on_their_surfaces() {
    let o = parse(ORACLE);
    let s = &o["seated"];
    let topo = Topo::from_json(&json!({ "vertices": s["vertices"], "edges": s["edges"], "faces": s["faces"] }));
    let (v, e) = seated(&topo.vertices, &topo.edges, &topo.faces);
    let got = summ(&json!({ "vertices": v, "edges": e.iter().map(Edge::to_json).collect::<Vec<_>>() }));
    assert_same("seated", &s["result"], &got);
}

#[test]
fn exact_circle_recovers_arcs_and_refuses_the_rest() {
    let o = parse(ORACLE);
    let s = &o["exactCircle"];
    let faces: Vec<Face> = s["faces"].as_array().unwrap().iter().map(Face::from_json).collect();
    let mut found = 0;
    for (i, (e, want)) in s["edges"].as_array().unwrap().iter().zip(s["result"].as_array().unwrap()).enumerate() {
        let edge = Edge::from_json(e);
        let got = match exact_circle(&edge, &faces) {
            Some(r) => {
                found += 1;
                json!({ "ok": edge_json(&r) })
            }
            None => json!({ "ok": null }),
        };
        assert_same(&format!("exactCircle[{i}]"), want, &got);
    }
    assert!(found >= 4);
}

#[test]
fn mesh_check_counts_open_and_flipped_edges() {
    let o = parse(ORACLE);
    for c in o["meshCheck"].as_array().unwrap() {
        let m = &c["mesh"];
        let pos: Vec<f64> = m["positions"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let idx: Vec<usize> = m["indices"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        let r = mesh_check(&pos, &idx);
        let got = json!({ "closed": r.closed, "volume": r.volume, "openEdges": r.open_edges, "flippedEdges": r.flipped_edges });
        assert_same("meshCheck", &c["result"], &got);
    }
}

#[test]
fn tangent_chain_follows_tangent_edges() {
    let o = parse(ORACLE);
    let t = &o["tangentChain"];
    let topo = Topo::from_json(&t["topo"]);
    for c in t["cases"].as_array().unwrap() {
        let list = |k: &str| -> Vec<usize> { c[k].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect() };
        let got = tangent_chain(&topo, &list("rows"), &list("picked"));
        assert_eq!(c["result"], json!(got), "rows {} picked {}", c["rows"], c["picked"]);
    }
}

#[test]
fn hostile_inputs() {
    // an empty mesh, a mesh whose indices point past its positions, an edge with no samples
    let r = mesh_check(&[], &[]);
    assert!(!r.closed);
    let r = mesh_check(&[0.0, 0.0, 0.0], &[0, 1, 2]);
    assert!(r.volume.is_nan());
    assert!(exact_circle(&Edge::default(), &[]).is_none());
    assert!(tangent_chain(&Topo::default(), &[], &[3]).len() == 1);
}
