//! apply-pc.js (0.17.0) against the module run under Node, on a stand-in project whose `change(label, fn, opts)` runs the
//! function on the state and records whether the state changed. Expected values are the JavaScript's own:
//!   node.sh ap_oracle.mjs > tests/data/apply_pc_oracle.json   (28 edits, applies and discards in sequence on pads and
//!   corridors: drafts, pending copies, an alignment's own corridor, missing keys, `auto` edits). The `keys` hint the
//!   JavaScript passes to `project.change` is not modelled in Rust.

mod oracle_util;
use cc_civil::apply_pc as ap;
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/apply_pc_oracle.json")).expect("oracle")
}
fn keys(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        Value::String(s) => vec![s.clone()],
        _ => Vec::new(),
    }
}
#[allow(clippy::type_complexity)]
fn edit_fn(name: &str) -> Box<dyn FnMut(&mut Value, &Value)> {
    match name {
        "raise" => Box::new(|w, _| {
            w["z"] = json!(w["z"].as_f64().unwrap_or(0.0) + 1.0);
            w["width"] = json!(w["width"].as_f64().unwrap_or(0.0) + 1.0);
        }),
        "rename" => Box::new(|w, _| w["name"] = json!("Renamed")),
        "aware" => Box::new(|w, st| {
            let n = |k: &str| st.get(k).and_then(Value::as_array).map_or(0, Vec::len);
            w["seen"] = json!(n("pads") * 10 + n("alignments"));
        }),
        _ => Box::new(|_, _| {}),
    }
}

#[test]
fn edits_applies_and_discards() {
    let o = oracle();
    let mut p = Project::new();
    p.state = o["in"]["base"].clone();
    let ops = o["in"]["ops"].as_array().expect("ops");
    for (i, op) in ops.iter().enumerate() {
        let name = op[0].as_str().expect("op");
        let ks = keys(&op[1]);
        let refs: Vec<&str> = ks.iter().map(String::as_str).collect();
        let steps_before = p.undo_stack.len();
        match name {
            "editPad" => {
                let mut f = edit_fn(op[2].as_str().expect("fn"));
                ap::edit_pad(&mut p, refs[0], "lbl", &mut *f, op[3].as_bool().unwrap_or(false));
            }
            "editCorridor" => {
                let mut f = edit_fn(op[2].as_str().expect("fn"));
                ap::edit_corridor(&mut p, refs[0], "lbl", &mut *f, op[3].as_bool().unwrap_or(false));
            }
            "applyPad" => {
                ap::apply_pad(&mut p, &refs, "lbl");
            }
            "discardPad" => {
                ap::discard_pad(&mut p, &refs, "lbl");
            }
            "applyCorridor" => {
                ap::apply_corridor(&mut p, &refs, "lbl");
            }
            _ => {
                ap::discard_corridor(&mut p, &refs, "lbl");
            }
        }
        let want = &o["steps"][i];
        assert_same(&want["state"], &p.state, &format!("step {i} {name}"));
        assert_eq!(
            p.undo_stack.len() > steps_before,
            want["changed"] == true,
            "step {i} {name}: one undo step exactly when the state changed"
        );
    }
}

#[test]
fn finders() {
    let o = oracle();
    let mut p = Project::new();
    p.state = o["in"]["base"].clone();
    let ops = o["in"]["ops"].as_array().expect("ops");
    let last = &o["steps"][ops.len() - 1]["state"];
    let got: Vec<Value> = ["pd1", "pd2", "pdX"].iter().map(|id| ap::pad_of(last, id).cloned().unwrap_or(Value::Null)).collect();
    assert_same(&o["pads"], &Value::Array(got), "padOf");
    let got: Vec<Value> =
        ["a1", "cr1", "cr2", "a3", "a4", "zz"].iter().map(|k| ap::corridor_of(last, k).cloned().unwrap_or(Value::Null)).collect();
    assert_same(&o["corr"], &Value::Array(got), "corridorOf");
    let fresh = &o["in"]["base"];
    let ids: Vec<Value> = ap::waiting_pads(fresh).iter().map(|x| x["id"].clone()).collect();
    assert_same(&o["waitingPads"], &Value::Array(ids), "waitingPads");
    let ids: Vec<Value> =
        ap::waiting_corridors(fresh).iter().map(|x| if x.get("id").is_some() { x["id"].clone() } else { x["name"].clone() }).collect();
    assert_same(&o["waitingCorridors"], &Value::Array(ids), "waitingCorridors");
    assert_same(&o["waitingEmpty"], &json!([ap::waiting_pads(&json!({})), ap::waiting_corridors(&json!({}))]), "waiting of nothing");
    assert_eq!(ap::aid_of(fresh, "cr1").as_deref(), Some("a1"));
    assert_eq!(ap::aid_of(fresh, "a3").as_deref(), Some("a3"));
    assert_eq!(ap::aid_of(fresh, "cr3").as_deref(), Some("a2"));
    assert_eq!(ap::aid_of(fresh, "a4"), None);
    assert_eq!(ap::aid_of(fresh, "zz"), None);
}
