//! lowerColumnsOnto / columnsOntoFootings (model-footings.js), memberUsers (sweeps-model.js) and the columns and beams half of scaleSizesIn
//! (scale-extra.js) of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b3_misc_oracle.json, made by tests/fp21b3_misc_oracle.mjs):
//!   node tests/fp21b3_misc_oracle.mjs tests/data <scratch dir> <release folder>
mod common_e;
use cc_bim::draw::element_types::slab_thickness;
use cc_bim::draw::elev_kinds::read_kinds;
use cc_bim::draw::model_beam_ops::read_beams;
use cc_bim::draw::model_columns::read_columns;
use cc_bim::draw::model_footings as ft;
use cc_bim::draw::scale_members::scale_member_sizes_in;
use cc_bim::draw::sweeps_model::member_users;
use common_e::{load, run_op};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn footings_users_and_scale() {
    let o = load("fp21b3_misc_oracle.json");
    let info = o["info"].clone();
    for op in o["ops"].as_array().unwrap() {
        let steps = op["steps"].as_array().unwrap().clone();
        let info = info.clone();
        run_op(base(), op, move |w| {
            let mut out: Vec<J> = Vec::new();
            for s in &steps {
                let lv = |i: u64| info["levels"][i as usize]["guid"].as_str().unwrap().to_string();
                let r: J = match s["fn"].as_str().unwrap() {
                    "foot" => {
                        let c = read_columns(w, None)?[s["col"].as_u64().unwrap() as usize].clone();
                        let dx = s.get("shift").and_then(J::as_f64).unwrap_or(0.0);
                        let spec = json!({"storey": lv(s["lv"].as_u64().unwrap()), "points": [[c.at[0] + dx, c.at[1]]], "lowerColumns": s["lower"], "top": s["top"], "width": 1500, "length": 1500});
                        let r = ft::place_footings(w, &spec, None)?;
                        json!({"id": r.id, "ids": r.ids, "n": r.made.len()})
                    }
                    "pile" => {
                        let c = read_columns(w, None)?[s["col"].as_u64().unwrap() as usize].clone();
                        let spec = json!({"storey": lv(s["lv"].as_u64().unwrap()), "points": [c.at], "top": s["top"], "diameter": 300});
                        let r = ft::place_piles(w, &spec)?;
                        json!({"ids": r.ids})
                    }
                    "onto" => {
                        let n = ft::columns_onto_footings_in(w, &lv(s["lv"].as_u64().unwrap()))?;
                        json!({"id": J::Null, "ids": [], "n": n})
                    }
                    "bases" => json!({"bases": read_columns(w, None)?.iter().map(|c| c.base_offset).collect::<Vec<_>>()}),
                    "users" => {
                        json!({"users": member_users(w).iter().map(|m| json!({"kind": m.kind, "guid": m.guid, "profileId": m.profile_id, "name": m.name})).collect::<Vec<_>>()})
                    }
                    "scale" => {
                        let mut t: Vec<String> = read_columns(w, None)?.iter().filter_map(|c| c.guid.clone()).collect();
                        t.extend(read_beams(w, None)?.iter().filter_map(|b| b.guid.clone()));
                        let t = if s.get("all").is_some() { t } else { t.into_iter().take(s["n"].as_u64().unwrap() as usize).collect() };
                        json!({"kept": scale_member_sizes_in(w, &t, s["k"].as_f64().unwrap())?})
                    }
                    "slabT" => json!({"t": slab_thickness(w, s["key"].as_str())?}),
                    "kinds" => {
                        let k = read_kinds(w)?;
                        json!({"beams": k.beams.iter().map(|b| json!([b.guid, b.width, b.depth])).collect::<Vec<_>>(),
                            "columns": k.columns.iter().map(|c| json!([c.guid, c.width, c.depth])).collect::<Vec<_>>(),
                            "stairs": k.stairs.iter().map(|x| x.guid.clone()).collect::<Vec<_>>()})
                    }
                    "beams" => {
                        json!({"b": read_beams(w, None)?.iter().map(|b| json!([b.width, b.depth, b.end_rise, b.blockouts.iter().map(|k| json!({"along": k.along, "length": k.length, "width": k.width, "depth": k.depth, "across": k.across, "down": k.down})).collect::<Vec<_>>()])).collect::<Vec<_>>()})
                    }
                    other => panic!("{other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
