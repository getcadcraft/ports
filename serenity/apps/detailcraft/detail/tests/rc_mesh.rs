//! rc/mesh.js (0.17: openings cut out of a sheet, wire runs round them, marks by cut-out) against the JS run under node. Oracle data:
//! tests/data/rc_mesh_oracle.json, made with `node --import ./reg.mjs o_mesh.mjs rc_mesh_oracle.json` (o_mesh.mjs lays 102 mesh layers of
//! slabs of three sizes, three sheet types, several start corners, shifts, removed and moved sheets and nine sets of openings, then marks,
//! lists and takes the wires of some of the pieces).

mod common;
use cc_detail::rc::mesh;
use common::{arr, deq};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_mesh_oracle.json")).unwrap_or(Value::Null)
}
#[test]
fn laid_marked_listed_and_wired() {
    let o = oracle();
    let cases = arr(&o["cases"]);
    assert_eq!(cases.len(), 102);
    let mut laids: Vec<Value> = Vec::new();
    let mut cut_pieces = 0;
    for c in &cases {
        let got = mesh::lay_mesh(&c["F"], &c["el"], c["key"].as_str().unwrap_or(""));
        cut_pieces += arr(&got["pieces"]).iter().filter(|p| p.get("cuts").is_some()).count();
        deq(&got, &c["L"], &format!("{} {}", c["F"]["U"], c["key"]));
        laids.push(got);
    }
    assert!(cut_pieces > 50, "{cut_pieces}");
    let marked = mesh::assign_marks(Value::Array(laids));
    let marks = arr(&o["marks"]);
    let ml = arr(&marked);
    assert_eq!(ml.len(), marks.len());
    let mut lettered = 0;
    for (l, w) in ml.iter().zip(marks.iter()) {
        let got: Vec<Value> = arr(&l["pieces"]).iter().map(|p| p["mark"].clone()).collect();
        lettered += got.iter().filter(|m| m.as_str().is_some_and(|s| s.len() > 2)).count();
        deq(&Value::Array(got), w, "marks");
    }
    assert!(lettered > 20);
    deq(&mesh::mesh_list(&marked), &o["list"], "list");
    let wires = arr(&o["wires"]);
    assert_eq!(wires.len(), 86);
    for w in &wires {
        let ci = w["ci"].as_u64().unwrap_or(0) as usize;
        let got = mesh::mesh_wires(&cases[ci]["F"], &ml[ci], &w["piece"]);
        deq(&Value::Array(got), &w["w"], &format!("wires {ci}"));
    }
}
