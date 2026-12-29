//! JS-oracle test for `cc_m3d::nurbs_nodes_solid` (nurbs/nodes-solid.js of the 0.17.0 tree, run under Node): `solid_value` of a box
//! (alone, and either of two in one patch set, and an id that is not there), `is_solid`, and `merge` (clashing ids renamed, the same
//! value twice, distinct ids, a value that is no solid). The patch sets are made by `box` in the JS and read back with `clean_doc`.
//! Expected values are the Node output (`data/nurbs_nodes_solid_oracle.json`):
//!   JSAPP=<app folder of the 0.17.0 JS> node g_nodes_solid.mjs > tests/data/nurbs_nodes_solid_oracle.json
//! Numbers agree to 1e-9; error codes and their variables exactly.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::{Caps, Doc, clean_doc, to_json};
use cc_m3d::nurbs_nodes_solid as ns;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_nodes_solid_oracle.json");

fn doc(v: &Value) -> Doc {
    let caps = Caps { items: 5000, cvs: 2_000_000, layers: 5000, name: 200, bytes: 64 * 1024 * 1024 };
    clean_doc(v, &caps).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn fail_json(e: &Fail) -> Value {
    let mut vars = serde_json::Map::new();
    for (k, v) in &e.vars {
        vars.insert(
            (*k).to_string(),
            match v {
                FailVar::Num(x) => json!(x),
                FailVar::Text(s) => json!(s),
            },
        );
    }
    json!({ "err": e.code, "vars": if vars.is_empty() { Value::Null } else { Value::Object(vars) } })
}

#[test]
fn nodes_solid_matches_js() {
    let want = parse(ORACLE);
    let d = &want["docs"];
    let (a, b, two) = (doc(&d["a"]), doc(&d["b"]), doc(&d["two"]));
    let (aid, bid, twoid) = (d["aid"].as_str().unwrap_or(""), d["bid"].as_str().unwrap_or(""), d["twoid"].as_str().unwrap_or(""));
    let va = ns::solid_value(&a, aid).unwrap_or_else(|e| panic!("{}", e.code));
    let vb = ns::solid_value(&b, bid).unwrap_or_else(|e| panic!("{}", e.code));
    let vc = ns::solid_value(&two, twoid).unwrap_or_else(|e| panic!("{}", e.code));
    let empty = cc_m3d::nurbs_doc::new_doc();
    let merged = |m: Result<ns::Merged, Fail>| match m {
        Ok(m) => json!({ "doc": to_json(&m.doc), "a": m.a, "b": m.b }),
        Err(e) => fail_json(&e),
    };
    let valued = |r: Result<Doc, Fail>| match r {
        Ok(x) => to_json(&x),
        Err(e) => fail_json(&e),
    };
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let got = match name {
            "a" => valued(ns::solid_value(&a, aid)),
            "two-first" => valued(ns::solid_value(&two, aid)),
            "two-second" => valued(ns::solid_value(&two, twoid)),
            "missing" => valued(ns::solid_value(&a, "nope")),
            "is-a" => json!(ns::is_solid(&va)),
            "is-doc" => json!(ns::is_solid(&a)),
            "is-two" => json!(ns::is_solid(&two)),
            "is-empty" => json!(ns::is_solid(&empty)),
            "merge-clash" => merged(ns::merge(&va, &vb)),
            "merge-self" => merged(ns::merge(&va, &va)),
            "merge-apart" => merged(ns::merge(&va, &vc)),
            "merge-notsolid" => merged(ns::merge(&va, &empty)),
            other => panic!("unknown case {other}"),
        };
        same(name, &got, &c["r"]);
    }
}
