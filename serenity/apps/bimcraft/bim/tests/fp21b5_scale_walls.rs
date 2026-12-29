//! scale-extra.js `scaleSizesIn` with walls (BimCraft 0.17.0) against the release's own answers (tests/data/fp21b5_scale_walls_oracle.json):
//!   node tests/fp21b5_scale_walls_oracle.mjs tests/data <scratch dir> <release folder> > tests/data/fp21b5_scale_walls_oracle.json
mod common_e;
use cc_bim::draw::model_beam_ops::read_beams;
use cc_bim::draw::model_columns::read_columns;
use cc_bim::draw::scale_walls::{report_json, scale_sizes_in};
use cc_bim::draw::wall_model::read_model_walls;
use cc_bim::draw::wall_taper::RawNum;
use cc_bim::draw::wall_write::{TaperChange, UpdateOpts, WallChanges, update_wall};
use common_e::{load, run_op};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn scale_sizes_with_walls() {
    let o = load("fp21b5_scale_walls_oracle.json");
    for op in o["ops"].as_array().unwrap() {
        let steps = op["steps"].as_array().unwrap().clone();
        run_op(base(), op, move |w| {
            let mut out: Vec<J> = Vec::new();
            for s in &steps {
                let walls = read_model_walls(w, None)?;
                let r: J = match s["fn"].as_str().unwrap() {
                    "taper" => {
                        let g = walls[s["wall"].as_u64().unwrap() as usize].base.guid.clone();
                        let raw = |k: &str| RawNum { nullish: false, n: s[k].as_f64().unwrap() };
                        let ch = WallChanges {
                            taper: TaperChange::Set {
                                ts: raw("ts"),
                                te: raw("te"),
                                fix: s.get("fix").and_then(J::as_str).map(str::to_string),
                            },
                            ..WallChanges::default()
                        };
                        update_wall(w, &g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, None)?;
                        json!({"n": J::Null})
                    }
                    "type" => {
                        let g = walls[s["wall"].as_u64().unwrap() as usize].base.guid.clone();
                        let ch = WallChanges { type_key: s["key"].as_str().map(str::to_string), ..WallChanges::default() };
                        update_wall(w, &g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, None)?;
                        json!({})
                    }
                    "scale" => {
                        let t: Vec<String> = match s.get("only") {
                            Some(l) => {
                                l.as_array().unwrap().iter().map(|i| walls[i.as_u64().unwrap() as usize].base.guid.clone()).collect()
                            }
                            None => {
                                let mut g: Vec<String> = walls.iter().map(|x| x.base.guid.clone()).collect();
                                g.extend(read_columns(w, None)?.iter().filter_map(|c| c.guid.clone()));
                                g.extend(read_beams(w, None)?.iter().filter_map(|b| b.guid.clone()));
                                g
                            }
                        };
                        report_json(scale_sizes_in(w, &t, s["k"].as_f64().unwrap(), None)?)
                    }
                    "walls" => json!({"walls": walls.iter().map(|x| json!({"guid": x.base.guid, "typeKey": x.base.type_key, "t": x.base.t,
                        "ts": x.ts, "te": x.te, "fix": x.fix, "height": x.base.height})).collect::<Vec<_>>()}),
                    other => panic!("{other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
