//! JS-oracle check of `cc_m3d::mesh_reduce::reduce` against mesh-reduce.js (modelcraft-v0.16.0, Node) on five
//! UV spheres (36 to 352 triangles, shares 0.5 and 0.25, keepBorders default). Oracle: `node red.mjs > data/mesh_reduce_oracle.json`.
mod m4common;
use cc_m3d::mesh_reduce::{ReduceInput, reduce};
use m4common::{oracle, same};
use serde_json::{Value, json};

#[test]
fn spheres() {
    let o = oracle(include_str!("data/mesh_reduce_oracle.json"));
    for (n, c) in o.as_array().cloned().unwrap_or_default().iter().enumerate() {
        let pos: Vec<f64> = c["positions"].as_array().cloned().unwrap_or_default().iter().filter_map(Value::as_f64).collect();
        let idx: Vec<u32> =
            c["indices"].as_array().cloned().unwrap_or_default().iter().filter_map(|x| x.as_u64().map(|v| v as u32)).collect();
        let r = reduce(&ReduceInput { positions: &pos, indices: &idx, paints: None, uvs: None }, c["share"].as_f64(), None, true)
            .expect("reduces");
        assert_eq!(r.indices.len(), c["r"]["indices"].as_array().map_or(0, Vec::len), "sphere {n}: triangles");
        same(&json!(r.indices), &c["r"]["indices"], &format!("sphere {n} indices"));
        same(&json!(r.positions), &c["r"]["positions"], &format!("sphere {n} positions"));
        same(&json!(r.deviation), &c["r"]["stats"]["deviation"], &format!("sphere {n} deviation"));
    }
}
