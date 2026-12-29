//! planting-model.js (BimCraft 0.17.0): the ops and reads of trees and plantings. Expected values come from the JavaScript's own ops
//! run in sequence on a model, recorded in data/fp20_b2_planting_oracle*.json by:
//!   node tests/fp20_b2_planting_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
//! GlobalIds are random in both runs: both sides' records have them masked (`<guid>`), and a later op names a tree or planting by its
//! place in `read_trees` / `read_plantings`.
mod common_e;
use std::collections::BTreeMap;

use cc_bim::draw::writer::W;
use cc_bim::planting_model as pm;
use cc_bim::wapi::Api;
use common_e::{close, line_json, load, open};
use serde_json::{Map, Value as J, json};

/// Every GlobalId-shaped text → `<guid>` (as the oracle masks it).
fn mask(v: &J) -> J {
    match v {
        J::String(s)
            if s.len() == 22
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
                && s.chars().any(|c| c.is_ascii_digit()) =>
        {
            json!("<guid>")
        }
        J::Array(a) => J::Array(a.iter().map(mask).collect()),
        J::Object(o) => J::Object(o.iter().map(|(k, x)| (k.clone(), mask(x))).collect()),
        _ => v.clone(),
    }
}

fn snap(api: &mut Api) -> BTreeMap<u64, String> {
    let w = W::new(api).unwrap();
    let mut m = BTreeMap::new();
    for i in 1..=(w.api.f.max_id as u64) {
        if let Ok(Some(l)) = w.api.line(i as f64) {
            m.insert(i, line_json(&l, true).to_string());
        }
    }
    m
}

fn tree_guid(api: &mut Api, i: usize) -> String {
    let mut w = W::new(api).unwrap();
    pm::read_trees(&mut w).unwrap().get(i).map_or("missing".into(), |t| t.guid.clone())
}
fn planting_guid(api: &mut Api, i: usize) -> String {
    let mut w = W::new(api).unwrap();
    pm::read_plantings(&mut w).unwrap().get(i).map_or("missing".into(), |t| t.guid.clone())
}
fn strings(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn reads(api: &mut Api, want: &J, tag: &str) {
    let mut w = W::new(api).unwrap();
    let trees = pm::read_trees(&mut w).unwrap();
    let mut w = W::new(api).unwrap();
    let plantings = pm::read_plantings(&mut w).unwrap();
    let (rows, total) = pm::plant_list(&trees);
    let table = pm::plant_list_rows(&rows, &|r| format!("L:{}", r.key));
    let mut w = W::new(api).unwrap();
    let ko = pm::keep_outs(&mut w);
    let got = json!({
        "trees": trees.iter().map(pm::Tree::json).collect::<Vec<_>>(),
        "plantings": plantings.iter().map(|p| json!({"id": p.id, "guid": p.guid, "name": p.name, "rec": p.rec, "count": p.count})).collect::<Vec<_>>(),
        "list": {"rows": rows.iter().map(|r| json!({"key": r.key, "name": r.name, "kind": r.kind, "count": r.count, "planted": r.planted, "single": r.single})).collect::<Vec<_>>(), "total": total},
        "rows": table,
        "keepOuts": ko,
    });
    close(&mask(&got), &want["reads"], tag);
}

fn run_sequence(d: &J) {
    let mut api = open(d["text"].as_str().unwrap().to_string());
    let (mut threw, mut done) = (0, 0);
    for (n, op) in d["ops"].as_array().unwrap().iter().enumerate() {
        let tag = format!("{} op {n} {}", d["name"], op["kind"]);
        let guid = |api: &mut Api, kind: &str| -> String {
            if let Some(g) = op["guid"].as_str() {
                return g.to_string();
            }
            let i = op[if kind == "tree" { "treeIndex" } else { "plantingIndex" }].as_u64().unwrap_or(0) as usize;
            if kind == "tree" { tree_guid(api, i) } else { planting_guid(api, i) }
        };
        let guids_of = |api: &mut Api, kind: &str| -> Vec<String> {
            let idx = if kind == "tree" { "treeIndexes" } else { "plantingIndexes" };
            let mut out: Vec<String> = op[idx]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|i| {
                            if kind == "tree" {
                                tree_guid(api, i.as_u64().unwrap() as usize)
                            } else {
                                planting_guid(api, i.as_u64().unwrap() as usize)
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.extend(strings(&op["guids"]));
            out
        };
        let g_tree = if op["kind"] == "changeTree" || op["kind"] == "moveTree" { guid(&mut api, "tree") } else { String::new() };
        let g_plant =
            if op["kind"] == "changePlanting" || op["kind"] == "releasePlanting" { guid(&mut api, "planting") } else { String::new() };
        let g_trees = if op["kind"] == "removeTrees" { guids_of(&mut api, "tree") } else { vec![] };
        let g_plants = if op["kind"] == "removePlantings" { guids_of(&mut api, "planting") } else { vec![] };
        let before = snap(&mut api);
        let top = api.f.max_id;
        let mut w = W::new(&mut api).unwrap();
        let out = w.run(|w| match op["kind"].as_str().unwrap() {
            "placeTree" => pm::place_tree(w, &op["spec"]),
            "placePlanting" => pm::place_planting(w, &op["spec"]),
            "changePlanting" => pm::change_planting(w, &g_plant, &op["ch"]),
            "changeTree" => pm::change_tree(w, &g_tree, &op["ch"]),
            "removeTrees" => pm::remove_trees(w, &g_trees),
            "releasePlanting" => pm::release_planting(w, &g_plant),
            "removePlantings" => pm::remove_plantings(w, &g_plants),
            "moveTree" => pm::move_tree_in(w, &g_tree, op["dx"].as_f64().unwrap(), op["dy"].as_f64().unwrap()).map(|_| J::Null),
            k => panic!("{k}"),
        });
        match (&out, op["threw"].as_str()) {
            (Err(e), Some(t)) => {
                threw += 1;
                assert_eq!(e.0, t, "{tag}: error")
            }
            (Err(e), None) => panic!("{tag}: Rust threw {:?}", e.0),
            (Ok(_), Some(t)) => panic!("{tag}: the JavaScript threw {t:?}"),
            (Ok((res, j)), None) => {
                done += 1;
                let wj = &op["result"]["journal"];
                close(&json!(j.created), &wj["created"], &format!("{tag}: created"));
                let mut a: Vec<f64> = j.before.iter().map(|(i, _)| *i).collect();
                let mut b: Vec<f64> = wj["before"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                a.sort_by(f64::total_cmp);
                b.sort_by(f64::total_cmp);
                assert_eq!(a, b, "{tag}: journal.before");
                let mut want = op["result"].clone();
                if let Some(o) = want.as_object_mut() {
                    o.remove("journal");
                }
                if want.as_object().is_some_and(Map::is_empty) {
                    want = J::Null;
                }
                close(res, &want, &format!("{tag}: result"));
            }
        }
        drop(w);
        let after = snap(&mut api);
        let mut changed = Map::new();
        let mut deleted = Vec::new();
        for (k, s) in &after {
            if before.get(k) != Some(s) {
                changed.insert(k.to_string(), serde_json::from_str(s).unwrap());
            }
        }
        for k in before.keys() {
            if !after.contains_key(k) {
                deleted.push(*k as f64);
            }
        }
        let _ = top;
        close(&mask(&J::Object(changed)), &mask(&op["changed"]), &format!("{tag}: changed"));
        close(&json!(deleted), &op["deleted"], &format!("{tag}: deleted"));
        if op.get("reads").is_some() {
            reads(&mut api, op, &format!("{tag}: reads"));
        }
    }
    // the layouts of some records on the model as it ends
    for l in d["layouts"].as_array().unwrap() {
        let mut w = W::new(&mut api).unwrap();
        let rec = l["rec"].as_object().cloned().unwrap_or_default();
        match (pm::layout(&mut w, &rec, &[], None, None), l["threw"].as_str()) {
            (Err(e), Some(t)) => assert_eq!(e.0, t),
            (Ok(r), None) => {
                let got = json!({
                    "rec": r.rec.json,
                    "skipped": r.skipped,
                    "plants": r.plants.iter().map(|p| json!({"x": p.x, "y": p.y, "z": p.z, "plant": p.plant.to_json()})).collect::<Vec<_>>(),
                });
                close(&got, &l["result"], &format!("{} layout {}", d["name"], l["rec"]));
            }
            (a, b) => panic!("layout {}: {:?} vs {b:?}", l["rec"], a.as_ref().map(|_| ())),
        }
    }
    assert!((threw >= 1 || d["name"] == "open") && done >= 4, "{threw} {done}");
}

#[test]
fn a_building_planted_and_changed_as_the_javascript_does() {
    run_sequence(&load("fp20_b2_planting_oracle_building.json"));
}

#[test]
fn an_open_site_planted_and_changed_as_the_javascript_does() {
    run_sequence(&load("fp20_b2_planting_oracle_open.json"));
}

#[test]
fn plants_become_tree_specs_as_in_the_javascript() {
    let d = load("fp20_b2_planting_oracle.json");
    for c in d["specOfPlant"].as_array().unwrap() {
        let p = &c["p"];
        let s = pm::spec_of_plant(
            p["kind"].as_str().unwrap(),
            p["width"].as_f64().unwrap(),
            p["height"].as_f64().unwrap(),
            p["shape"].as_str(),
            p["leaf"].as_bool(),
        );
        let got = json!({"height": s.height, "crown": s.crown, "shape": s.shape, "trunkClear": s.trunk_clear, "trunkDia": s.trunk_dia, "leaf": s.leaf});
        close(&got, &c["result"], &format!("specOfPlant {p}"));
        // what is packed is unpacked again
        let back = pm::unpack_spec(&cc_bim::wapi::P::s(&pm::pack_spec(&s)));
        assert_eq!(back, s);
    }
    assert_eq!(d["consts"]["TREE_PSET"], pm::TREE_PSET);
    assert_eq!(d["consts"]["PLANTING_PSET"], pm::PLANTING_PSET);
    assert_eq!(d["consts"]["MIX_DEFAULT"], pm::mix_default());
    assert_eq!(d["consts"]["PLANTING_DEFAULTS"], J::Object(pm::planting_defaults()));
    assert_eq!(json!([d["consts"]["LIMITS"]["plants"], d["consts"]["LIMITS"]["mix"]]), json!([pm::PLANTS_MAX, pm::MIX_MAX]));
}
