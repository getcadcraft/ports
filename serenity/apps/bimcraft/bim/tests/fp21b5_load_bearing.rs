//! load-bearing.js of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b5_lb_oracle.json, made by tests/fp21b5_lb_oracle.mjs on
//! tests/data/fp21b3_base.ifc and tests/data/fp19b1_e_base.ifc (doors)): the tick, type defaults, the structure set, the view switch, the scene filters.
//!   node tests/fp21b5_lb_oracle.mjs tests/data <scratch dir> <release folder> > tests/data/fp21b5_lb_oracle.json
mod common_e;
use cc_bim::draw::load_bearing as lb;
use cc_bim::draw::writer::W;
use cc_io_ifc::model::Id;
use common_e::{close, load, open, run_op};
use serde_json::{Value as J, json};
use std::collections::HashSet;

const CLS: [&str; 8] = [
    "IFCWALL",
    "IFCWALLSTANDARDCASE",
    "IFCSLAB",
    "IFCSLABSTANDARDCASE",
    "IFCCOLUMN",
    "IFCCOLUMNSTANDARDCASE",
    "IFCBEAM",
    "IFCBEAMSTANDARDCASE",
];

fn text(file: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn all_ids(w: &W<'_>) -> Vec<Id> {
    CLS.iter().flat_map(|c| w.ids(c)).collect()
}
fn sorted(set: &HashSet<String>) -> Vec<String> {
    let mut v: Vec<String> = set.iter().cloned().collect();
    v.sort();
    v
}
fn opt(v: Option<lb::LoadBearing>) -> J {
    v.map_or(J::Null, |x| x.to_json())
}

#[test]
fn tick_defaults_and_structure() {
    let o = load("fp21b5_lb_oracle.json");
    for m in o["models"].as_array().unwrap() {
        let file = m["file"].as_str().unwrap().to_string();
        let want_all: Vec<f64> = m["all"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        {
            let mut api = open(text(&file));
            let w = W::new(&mut api).unwrap();
            assert_eq!(all_ids(&w), want_all, "{file}: the elements");
        }
        for op in m["ops"].as_array().unwrap() {
            let steps = op["steps"].as_array().cloned().unwrap_or_default();
            let want_all = want_all.clone();
            run_op(text(&file), op, move |w| {
                let mut out: Vec<J> = Vec::new();
                let guid = |w: &mut W<'_>, i: usize| w.guid_of(want_all[i]).unwrap().unwrap();
                for s in &steps {
                    let r: J = match s["fn"].as_str().unwrap() {
                        "read" => {
                            let set = lb::structure_set(w)?;
                            let defaults = lb::type_defaults(w)?;
                            let of: Vec<J> = want_all.iter().map(|id| json!([id, opt(lb::load_bearing_of(w, *id).unwrap())])).collect();
                            let values: Vec<J> = lb::load_bearing_values(w)?.into_iter().map(|(i, v)| json!([i, v])).collect();
                            let differs: Vec<J> = lb::load_bearing_differs(w)?
                                .into_iter()
                                .map(|d| json!({"id": d.id, "guid": d.guid, "kind": d.kind, "typeKey": d.type_key, "value": d.value, "typeValue": d.type_value}))
                                .collect();
                            let word: Vec<J> = want_all.iter().map(|id| json!(lb::load_bearing_word(w, *id, &defaults).unwrap())).collect();
                            let mut keys: Vec<String> = lb::structure_keys(w, 100000.0)?
                                .iter()
                                .map(|k| match k {
                                    lb::StructKey::Text(t) => t.clone(),
                                    lb::StructKey::Num(b) => cc_bim::js::num_str(f64::from_bits(*b)),
                                })
                                .collect();
                            keys.sort();
                            let hosted: Vec<Id> = ["IFCDOOR", "IFCWINDOW", "IFCOPENINGELEMENT"].iter().flat_map(|c| w.ids(c)).collect();
                            let host: Vec<J> = hosted.into_iter().map(|id| json!([id, lb::host_wall_of(w, id)])).collect();
                            json!({"of": of, "set": sorted(&set), "defaults": defaults.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "values": values,
                                "differs": differs, "word": word, "keys": keys, "host": host})
                        }
                        "setLB" => {
                            let g: Vec<String> =
                                s["idx"].as_array().unwrap().iter().map(|i| guid(w, i.as_u64().unwrap() as usize)).collect();
                            let ids = lb::set_load_bearing_in(w, &g, s["value"].as_bool())?;
                            json!({"id": ids.first(), "ids": ids})
                        }
                        "typeDef" => {
                            let (id, ids) =
                                lb::set_type_default_in(w, s["kind"].as_str().unwrap(), s["key"].as_str().unwrap(), s["value"].as_bool())?;
                            json!({"id": id, "ids": ids})
                        }
                        "mode" => match s["set"].as_str() {
                            Some(m) => json!({"id": lb::set_structure_mode_in(w, s["key"].as_str().unwrap(), m)?}),
                            None => json!({"mode": lb::structure_mode(w, s["key"].as_str().unwrap())?}),
                        },
                        other => panic!("{other}"),
                    };
                    out.push(r);
                }
                Ok(json!({"steps": out}))
            });
        }
    }
}

fn set_of(v: &[&str]) -> HashSet<lb::StructKey> {
    v.iter().map(|s| lb::StructKey::Text(s.to_string())).collect()
}

#[test]
fn scene_filters() {
    let o = load("fp21b5_lb_oracle.json");
    let scene = json!({"walls": [{"key": "k1", "guid": "g1", "poly": [1], "pieces": [2], "extra": 1}, {"key": "k2", "guid": "g9", "poly": [3], "pieces": [4]}, {"key": 7, "guid": "gx"}],
        "through": [{"key": "k1", "guid": "g1", "a": 1}, {"key": "k3", "guid": "g3", "a": 2}],
        "cut": [{"key": "k1", "segs": [1]}, {"key": "k2", "segs": [2], "z": 1}, {"key": "k5", "segs": [3]}],
        "symbols": [{"key": "s1", "guid": "g9", "wall": "k1", "lines": [1]}, {"key": "s2", "guid": "g8", "lines": [2], "arcs": [], "dashed": true, "poly": [1], "box": [1], "solid": [1, 2]},
            {"key": "s3", "mark": "A", "lines": [3]}, {"key": "s4", "callout": 1}, {"key": "s5", "solid": 0}, {"key": "g2", "lines": []}], "below": [1], "above": [2], "wallEdges": [1]});
    let set = set_of(&["g1", "g2", "k5", "7"]);
    let got: Vec<J> = ["off", "fade", "hide", "zz"].iter().map(|m| lb::apply_structure(&scene, m, Some(&set))).collect();
    for (i, g) in got.iter().enumerate() {
        close(g, &o["scene"][i]["r"], &format!("scene {i}"));
    }
    close(&lb::apply_structure(&scene, "fade", None), &o["scene"][4]["r"], "scene noset");
    close(&lb::apply_structure(&J::Null, "fade", Some(&set)), &o["scene"][5]["r"], "scene null");
    close(
        &lb::apply_structure(&json!({"walls": [{"key": "a", "guid": "b"}], "wallEdges": [1]}), "hide", Some(&set)),
        &o["scene"][6]["r"],
        "hide empty",
    );
    let view = json!({"lines": [[0, 0, 1, 1, 100], [0, 0, 2, 2, 200], [1, 1, 2, 2], [1, 1, 3, 3, null]], "cuts": [{"key": 100, "loops": [1]}, {"key": 200, "loops": [2]}, {"loops": [3]}],
        "faces": [{"key": 100}, {"key": 300}, {}], "ground": 1});
    let mut keys = set_of(&["g1"]);
    keys.insert(lb::StructKey::num(100.0));
    for (i, m) in ["off", "fade", "hide"].iter().enumerate() {
        close(&lb::apply_structure_view(&view, m, Some(&keys)), &o["view"][i]["r"], &format!("view {m}"));
    }
    close(&lb::apply_structure_view(&view, "fade", None), &o["view"][3]["r"], "view nokeys");
    close(&lb::apply_structure_view(&json!({"x": 1}), "fade", Some(&keys)), &o["view"][4]["r"], "view nolines");
    close(&lb::apply_structure_view(&json!({"lines": [[1, 1, 1, 1, 5]]}), "fade", Some(&keys)), &o["view"][5]["r"], "view nofaces");
    let strings: HashSet<String> = ["g1", "g2"].iter().map(|s| s.to_string()).collect();
    let (a, b) = lb::classify_structure(&["g1".into(), "zz".into(), "g2".into()], Some(&strings));
    close(&json!({"structure": a, "others": b}), &o["classify"], "classify");
    let (a, b) = lb::classify_structure(&["g1".into()], None);
    close(&json!({"structure": a, "others": b}), &o["classify2"], "classify none");
}
