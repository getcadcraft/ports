//! array.js against the JS run under node. Oracle data: tests/data/array_oracle.json, made with
//! `node --import ./reg.mjs o_array.mjs array_oracle.json` (o_array.mjs imports app/array.js, model.js, builtup.js and clipboard.js of
//! DetailCraft 0.17.0: 29 counts and steps, hostile ones included; three arrays of a built-up beam in a line and turned, read back from
//! the model's members; every expected value is what the JS returned).

mod common;
use cc_detail::array;
use cc_detail::model::{Model, starter_state};
use cc_detail::{builtup, clipboard};
use common::{arr, deq};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/array_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn transforms() {
    let o = oracle();
    let (mut ok, mut bad) = (0, 0);
    for r in arr(&o["xfs"]) {
        match array::array_xfs(&r["n"], &r["st"]) {
            Ok(x) => {
                ok += 1;
                let got: Vec<Value> = x.iter().map(cc_detail::transform::Xf::j).collect();
                deq(&json!(got), &r["r"], &format!("{} {}", r["n"], r["st"]));
            }
            Err(e) => {
                bad += 1;
                assert_eq!(r["r"]["threw"], json!(e), "{} {}", r["n"], r["st"]);
            }
        }
    }
    assert!(ok >= 8 && bad >= 15, "{ok} {bad}");
}

#[test]
fn copies_in_the_model() {
    let o = oracle();
    for r in arr(&o["into"]) {
        let mut m = Model::new(starter_state("S"));
        let ids = m.change("builtup", |tx| builtup::add_builtup(tx, &r["spec"])).unwrap_or(Value::Null);
        let refs: Vec<Value> = ["web", "bottom", "top"].iter().map(|k| json!({ "kind": "member", "id": ids[*k] })).collect();
        deq(&json!(refs), &r["refs"], "refs");
        let clip = clipboard::copy_clip(&m.state, &refs, true, "t").and_then(|c| c.get("clip").cloned()).unwrap_or(Value::Null);
        let read = clipboard::read_clip(&clip).unwrap_or(Value::Null);
        let xfs = array::array_xfs(&r["xs"][0], &r["xs"][1]).unwrap_or_default();
        let res = m.change("array", |tx| array::array_into(tx, &read, &xfs)).unwrap_or(Value::Null);
        deq(&res, &r["r"], "result");
        let st = m.state.to_value();
        // the names are words of the catalog (the JS run had the key for each): left out
        let strip = |v: &Value| -> Value {
            let mut v = v.clone();
            for m in v.as_array_mut().into_iter().flatten() {
                m.as_object_mut().map(|o| o.remove("name"));
            }
            v
        };
        deq(&strip(&st["members"]), &strip(&r["members"]), "members");
        deq(&st["connections"], &r["connections"], "connections");
    }
}
