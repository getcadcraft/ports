//! The marks a model keeps (model.js of 0.17.0): `keepMarks`, `releaseMarks` and `keptMarks` read from a file. Oracle: tests/oracle_js/o_kept_model.mjs
//! (`DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_kept_model.mjs ../data/kept_model_oracle.json`).

mod common;
use cc_detail::model::{Model, starter_state};
use common::{arr, deq};
use serde_json::{Value, json};

fn call(m: &mut Model, op: &str, args: &[Value]) -> Result<Option<Value>, String> {
    let a = args.to_vec();
    m.change(op, move |tx| tx.call(op, &a))
}

#[test]
fn kept_marks_in_the_model() {
    let o: Value = serde_json::from_str(include_str!("data/kept_model_oracle.json")).unwrap_or(Value::Null);
    let list = arr(&o["list"]);
    let mut a = Model::new(starter_state("K"));
    call(&mut a, "keepMarks", &[json!(list.get(..2).unwrap_or(&[]))]).expect("keep");
    deq(&a.state.to_value(), &o["s1"], "after the first two");
    call(&mut a, "keepMarks", &[json!(list.get(2..).unwrap_or(&[]))]).expect("keep more");
    deq(&a.state.to_value(), &o["s2"], "after the rest");
    assert_eq!(a.to_json(), o["j2"].as_str().unwrap_or(""));
    assert_eq!(arr(&a.state.to_value()["keptMarks"]).len(), 4, "bad records and a repeated id are one record each");
    call(&mut a, "releaseMarks", &[]).expect("release");
    deq(&a.state.to_value(), &o["released"], "released");
    assert!(a.state.get("keptMarks").is_none());
    let mut m = Model::new(starter_state("X"));
    m.load(&Value::from(serde_json::to_string(&o["file"]).unwrap_or_default())).expect("load");
    deq(&m.state.to_value(), &o["read"]["state"], "state read");
    assert_eq!(m.to_json(), o["read"]["json"].as_str().unwrap_or(""));
}
