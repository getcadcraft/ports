//! A purlin cleat in the model (model.js of 0.17.0): `addConnection`, `updateConnection`, and a file with purlin connections read. Oracle: tests/oracle_js/
//! o_purlin_model.mjs (`DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_purlin_model.mjs ../data/purlin_model_oracle.json`).

mod common;
use cc_detail::i18n::t0;
use cc_detail::model::{Model, starter_state};
use common::{arr, deq};
use serde_json::{Value, json};

fn call(m: &mut Model, op: &str, args: &[Value]) -> Result<Option<Value>, String> {
    let a = args.to_vec();
    m.change(op, move |tx| tx.call(op, &a))
}
fn id(r: Result<Option<Value>, String>) -> Value {
    r.ok().flatten().unwrap_or(Value::Null)
}

#[test]
fn purlin_cleats_in_the_model() {
    let o: Value = serde_json::from_str(include_str!("data/purlin_model_oracle.json")).unwrap_or(Value::Null);
    let mut a = Model::new(starter_state("P"));
    let beam =
        id(call(&mut a, "addMember", &[json!({ "type": "beam", "profile": "W12x50", "start": [0, 0, 3000], "end": [6000, 0, 3000] })]));
    let pu = id(call(
        &mut a,
        "addMember",
        &[json!({ "type": "beam", "profile": "C6x13", "start": [1000, -2000, 3200], "end": [1000, 2000, 3200] })],
    ));
    assert_eq!(json!({ "beam": beam, "pu": pu }), json!({ "beam": o["ids"]["beam"], "pu": o["ids"]["pu"] }));
    let j1 = id(call(
        &mut a,
        "addConnection",
        &[json!({ "type": "purlin", "purlin": pu, "support": beam, "params": { "rows": 3, "tp": 8, "slotPu": 4 } })],
    ));
    assert_eq!(j1, o["ids"]["j1"]);
    let tries = [
        json!({ "type": "purlin", "purlin": pu, "support": beam }),
        json!({ "type": "purlin", "purlin": beam, "support": beam }),
        json!({ "type": "purlin", "purlin": "m999", "support": beam }),
    ];
    for (i, c) in tries.iter().enumerate() {
        let e = call(&mut a, "addConnection", std::slice::from_ref(c)).err();
        assert_eq!(e, o["errs"][i].as_str().map(t0), "refusal {i}");
    }
    call(&mut a, "updateConnection", &[j1, json!({ "weld": 6, "walls": 0 })]).expect("update");
    deq(&a.state.to_value(), &o["a"]["state"], "state after the edits");
    assert_eq!(a.to_json(), o["a"]["json"].as_str().unwrap_or(""));
    // a file: params against the purlin defaults, a purlin on itself and a missing member dropped (one warning)
    let mut m = Model::new(starter_state("X"));
    let warnings = m.load(&Value::from(serde_json::to_string(&o["file"]).unwrap_or_default())).expect("load");
    assert_eq!(warnings.len(), arr(&o["read"]["warnings"]["warnings"]).len());
    deq(&m.state.to_value(), &o["read"]["state"], "state read");
    assert_eq!(m.to_json(), o["read"]["json"].as_str().unwrap_or(""));
    let conns = cc_detail::state::conns(&m.state);
    assert_eq!(conns.len(), 1);
    assert_eq!((conns[0].kind.as_str(), conns[0].purlin.as_deref(), conns[0].support.as_deref()), ("purlin", Some("m2"), Some("m1")));
    assert_eq!(conns[0].p("tp"), 6.0);
    assert_eq!(conns[0].p("rows"), 4.0);
}
