//! JS-oracle tests for `cc_m3d::size_tree` (size-map.js at modelcraft-v0.16.0, Node): `sizeTree` on six models (empty,
//! shapes and components placed more than once, a mesh definition, odd names, file heads with pictures, materials and
//! other parts, an empty picture list), each read from the file the JS wrote, so the measured sizes also check that
//! `def_value` writes what `defToJSON` does. Oracle: `node sz.mjs > data/size_tree_oracle.json`.

mod m4common;
use cc_m3d::Model;
use cc_m3d::size_tree::*;
use m4common::{oracle, same};

const ORACLE: &str = include_str!("data/size_tree_oracle.json");

#[test]
fn trees() {
    let o = oracle(ORACLE);
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let label = c["label"].as_str().unwrap_or("");
        let mut m = Model::new();
        m.load(&c["j"], false).expect("loads");
        let tree = size_tree(&m, &c["head"]);
        same(&tree.to_value(), &c["tree"], &format!("sizeTree {label}"));
        // in slices of two definitions, with no abort: the same tree
        let mut hands = 0;
        let sliced = size_tree_sliced(&m, &c["head"], 2, &mut || {
            hands += 1;
            false
        })
        .expect("not aborted");
        same(&sliced.to_value(), &c["tree"], &format!("sizeTreeAsync {label}"));
        assert_eq!(hands, m.defs.len() / 2, "{label}: hand-overs");
        if m.defs.len() >= 2 {
            assert!(size_tree_sliced(&m, &c["head"], 1, &mut || true).is_none(), "{label}: aborted");
        }
    }
    same(
        &serde_json::json!([b64_bytes(0), b64_bytes(1), b64_bytes(3), b64_bytes(4), b64_bytes(100)]),
        &serde_json::json!([2, 6, 6, 10, 138]),
        "b64Bytes",
    );
}
