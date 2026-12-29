//! materialKey, frameOfElement, anyJoin, hasCutters, takeQuantities and restoreQuantities of joins-model.js (draw/joins_read.rs).
//! Expected values come from the JavaScript (BimCraft 0.17.0) run on the same text (data/fp19b1_j_base.ifc), recorded in
//! data/fp19b1_j_oracle.json by:
//!   node tests/fp19b1_j_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::joins_model::JoinElement;
use cc_bim::draw::joins_read as jr;
use cc_bim::draw::writer::W;
use cc_bim::wapi::{Api, P};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_j_oracle.json");
const BASE: &str = include_str!("data/fp19b1_j_base.ifc");

fn kind_of(name: &str) -> Option<&'static str> {
    match name {
        "Qty wall" | "Qty wall 2" | "Qty wall no area" | "Qty wall touched" => Some("wall"),
        "Slab" => Some("floor"),
        "Column" => Some("column"),
        _ => None,
    }
}
fn elements(w: &mut W<'_>) -> Vec<JoinElement> {
    let mut out = Vec::new();
    for cls in ["IFCWALL", "IFCSLAB", "IFCCOLUMN"] {
        for id in w.ids(cls) {
            let l = w.must(id).expect("line");
            let name = l.a("Name").val_str().unwrap_or_default();
            if let Some(kind) = kind_of(&name) {
                out.push(JoinElement { id, guid: l.a("GlobalId").val_str().unwrap_or_default(), kind, name });
            }
        }
    }
    out
}
fn qty(w: &mut W<'_>, id: cc_io_ifc::model::Id, set: &str, name: &str) -> J {
    let Some((_, _, d)) = w.def_named(id, set).expect("def") else { return J::Null };
    for h in d.a("Quantities").hrefs() {
        let q = w.must(h).expect("q");
        if q.a("Name").val_str().as_deref() == Some(name) {
            let v = if name == "NetVolume" { q.a("VolumeValue") } else { q.a("AreaValue") };
            return json!(v.val().number());
        }
    }
    J::Null
}
fn state(w: &mut W<'_>) -> J {
    let mut out = Vec::new();
    for e in elements(w) {
        let set = match e.kind {
            "wall" => "Qto_WallBaseQuantities",
            "floor" => "Qto_SlabBaseQuantities",
            _ => "Qto_ColumnBaseQuantities",
        };
        let area = match e.kind {
            "wall" => qty(w, e.id, set, "NetSideArea"),
            "floor" => qty(w, e.id, set, "NetArea"),
            _ => J::Null,
        };
        let deduct = match w.read_pset(e.id, "CadCraft_JoinDeduct").expect("pset") {
            None => J::Null,
            Some(ps) => {
                J::Object(ps.iter().map(|(k, v)| (k.clone(), if let P::Num(n) = v { json!(n) } else { json!(v.string()) })).collect())
            }
        };
        out.push(json!({ "name": e.name, "vol": qty(w, e.id, set, "NetVolume"), "area": area, "deduct": deduct }));
    }
    J::Array(out)
}

#[test]
fn fp19b1_join_materials_frames_and_quantities_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut bad: Vec<String> = Vec::new();
    // materials and frames, for every wall in file order
    let mut mats = Vec::new();
    let mut frames = Vec::new();
    for id in w.ids("IFCWALL") {
        let name = w.must(id).expect("line").a("Name").val_str().unwrap_or_default();
        mats.push(json!([name, jr::material_key(&mut w, id).expect("material")]));
        frames.push(json!([name, jr::frame_of_element(&mut w, id).expect("frame").to_vec()]));
    }
    for (k, v) in [("material", J::Array(mats)), ("frame", J::Array(frames))] {
        if let Err(e) = fp19f_common::same(&v, &doc[k], k) {
            bad.push(e);
        }
    }
    let flags = json!([{ "anyJoin": jr::any_join(&mut w).expect("join"), "hasCutters": jr::has_cutters(&mut w).expect("cutters") }]);
    if let Err(e) = fp19f_common::same(&flags, &doc["flags"], "flags") {
        bad.push(e);
    }
    // who wins, every ordered pair
    let all = elements(&mut w);
    let mut winners = Vec::new();
    for x in &all {
        for y in &all {
            let y_wins = jr::default_winner(&mut w, x, y, None).expect("winner");
            winners.push(json!([x.name, y.name, if y_wins { &y.name } else { &x.name }]));
        }
    }
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let label = s["label"].as_str().unwrap_or("");
        w.run(|w| {
            let by = |w: &mut W<'_>, n: &str| elements(w).into_iter().find(|e| e.name == n).expect("element");
            match label {
                "take wall" => {
                    let e = by(w, "Qty wall");
                    jr::take_quantities(w, &e, 2.5, 3.0)?
                }
                "take wall no area asked" => {
                    let e = by(w, "Qty wall 2");
                    jr::take_quantities(w, &e, 1.0, 0.0)?
                }
                "take wall without area quantity" => {
                    let e = by(w, "Qty wall no area");
                    jr::take_quantities(w, &e, 1.0, 2.0)?
                }
                "take floor beyond its volume" => {
                    let e = by(w, "Slab");
                    jr::take_quantities(w, &e, 99.0, 99.0)?
                }
                "take column" => {
                    let e = by(w, "Column");
                    jr::take_quantities(w, &e, 0.5, 1.0)?
                }
                "take element with no set" => {
                    let mut e = elements(w)[0].clone();
                    for id in w.ids("IFCWALL") {
                        if w.must(id)?.a("Name").val_str().as_deref() == Some("No material") {
                            e.id = id;
                        }
                    }
                    jr::take_quantities(w, &e, 1.0, 1.0)?
                }
                "restore all" => {
                    let l = elements(w);
                    jr::restore_quantities(w, &l)?
                }
                "take wall again" => {
                    let e = by(w, "Qty wall");
                    jr::take_quantities(w, &e, 1.0, 1.0)?
                }
                "someone rewrote the volume, then restore" => {
                    let e = by(w, "Qty wall");
                    w.upsert_qto(e.id, "Qto_WallBaseQuantities", &[("NetVolume".to_string(), "volume", 7e9)])?;
                    let l = elements(w);
                    jr::restore_quantities(w, &l)?
                }
                other => panic!("unknown step {other}"),
            }
            Ok(json!({}))
        })
        .expect("step");
        if let Err(e) = fp19f_common::same(&state(&mut w), &s["state"], &format!("step#{i} {label}")) {
            bad.push(e);
        }
    }
    if let Err(e) = fp19f_common::same(&J::Array(winners), &doc["winners"], "winners") {
        bad.push(e);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(10).collect::<Vec<_>>());
}
