//! recognize.js `recognizeJoints` of DetailCraft 0.17.0 against the JS run under node. Oracle data: tests/data/recognize_oracle.json, field `recog`
//! (made with `DC_APP=<DetailCraft 0.17.0 app folder> node --import ./reg.mjs o_recog.mjs recognize_oracle.json`; the same file the looseJoints
//! test reads): plates on a column, anchor rods, a far bolt, a frame of every kind of connection taken apart into plates, holes and bolts, and
//! that frame with one thing changed. Every number of every connection found (all its params), the bolts, plates, member ends moved, holes drilled
//! and the reasons for the joints left are compared to 1e-9.

mod common;
use cc_detail::build::build;
use cc_detail::marks::mark_parts;
use cc_detail::model::read_model_json;
use cc_detail::recognize::recognize_joints;
use common::deq;
use serde_json::Value;

#[test]
fn recognize_joints_as_the_js_finds_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/recognize_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 12);
    let mut found = 0;
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
        let b = build(&state).expect("build");
        let marks = mark_parts(&b, 1.0, false);
        let got = recognize_joints(&state, &b, &marks);
        deq(&got.j(), &c["recog"], name);
        found += got.found.len();
    }
    assert_eq!(found, 50, "{found}");
}

/// Moment connections (flange plates and a web tab, level and sloped), shear tabs on a column's web and at sloped beams, and tubes with a plate
/// in their end bolted to a gusset: tests/data/recognize_017_extra_oracle.json, made with `DC_APP=<DetailCraft 0.17.0 app folder> node --import
/// ./reg.mjs o_recog2.mjs recognize_017_extra_oracle.json` (a frame of those taken apart into plates, holes and bolts, as the first file's).
#[test]
fn moment_tab_and_gusset_joints_as_the_js_finds_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/recognize_017_extra_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 11);
    let mut kinds: Vec<String> = Vec::new();
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
        let b = build(&state).expect("build");
        let marks = mark_parts(&b, 1.0, false);
        let got = recognize_joints(&state, &b, &marks);
        deq(&got.j(), &c["recog"], name);
        kinds.extend(got.found.iter().filter_map(|s| s.conn["type"].as_str().map(str::to_string)));
    }
    for k in ["moment", "sheartab", "gusset"] {
        assert!(kinds.iter().any(|x| x == k), "{k} not found");
    }
}

/// `applyJoints`: the connections take the place of the loose plates, holes and bolts, in one edit.
#[test]
fn apply_joints_replaces_the_loose_steel() {
    use cc_detail::model::Model;
    use cc_detail::recognize::apply_joints;
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/recognize_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let c = all.iter().find(|c| c["name"] == "every kind, taken apart").expect("case");
    let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
    let b = build(&state).expect("build");
    let marks = mark_parts(&b, 1.0, false);
    let got = recognize_joints(&state, &b, &marks);
    assert_eq!(got.found.len(), 8);
    let mut m = Model::new(state);
    let (n_before, bolts_before) = (m.state.list("members").len(), cc_detail::js::arr(m.state.get("bolts")).len());
    let ids = m.change("recognize", |tx| Ok(apply_joints(tx, &got.found))).expect("change");
    assert_eq!(ids.len(), 8);
    let (n_after, bolts_after) = (m.state.list("members").len(), cc_detail::js::arr(m.state.get("bolts")).len());
    assert_eq!(n_before - n_after, 8, "one plate per joint goes");
    assert_eq!(bolts_before - bolts_after, got.found.iter().map(|s| s.bolts.len()).sum::<usize>());
    assert_eq!(m.state.list("connections").len(), 8);
    // the model built again has no loose joints left to recognize
    let b2 = build(&m.state).expect("build");
    let marks2 = mark_parts(&b2, 1.0, false);
    assert!(recognize_joints(&m.state, &b2, &marks2).found.is_empty());
}
