//! The writing part of wall-adopt.js 0.17 (draw/wall_adopt.rs: `write_wall`, `adopt_walls_in`, `adopted_thickness`): adoptWallsIn on the
//! files of data/wall_adopt_more_oracle.json and adoptedThickness (as the inner steps of saveWallAssembly, see wall_ops.rs). Expected values
//! come from the JavaScript (BimCraft 0.17.0), recorded in data/wall_adopt_run_oracle.json by:
//!   node tests/wall_adopt_more_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
//!   node tests/wall_adopt_run_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::draw::wall_adopt as wa;
use cc_bim::draw::wall_ops::{self as wo, Ctx, PlainHost};
use cc_bim::draw::wall_shape_write::ShapeWriter;
use cc_bim::draw::wall_write::Hooks;
use common_e::{edits, load, run_op};
use serde_json::{Value as J, json};

/// The text of each file: whole, or a small edit of another.
fn texts(d: &J) -> HashMap<String, String> {
    let t = d["texts"].as_object().unwrap();
    let mut out: HashMap<String, String> = HashMap::new();
    for (k, v) in t {
        if let Some(s) = v.as_str() {
            out.insert(k.clone(), s.to_string());
        }
    }
    for (k, v) in t {
        if v.is_object() {
            let base = out.get(v["from"].as_str().unwrap()).unwrap().clone();
            out.insert(k.clone(), edits(&base, &v["edits"]));
        }
    }
    out
}

fn guid(n: u64) -> String {
    format!("0AdoptFixture{n:09}").chars().take(22).collect()
}

#[test]
fn adopt_writes_agree_with_the_javascript() {
    let all = texts(&load("wall_adopt_more_oracle.json"));
    let d = load("wall_adopt_run_oracle.json");
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let text = all.get(sc["text"].as_str().unwrap()).unwrap().clone();
        let steps = sc["steps"].as_array().unwrap().clone();
        run_op(text, &sc["op"], move |w| {
            let mut results: Vec<J> = Vec::new();
            for s in &steps {
                let g = |v: &J| v.as_u64().map_or_else(|| v.as_str().unwrap_or("").to_string(), guid);
                let mut host = PlainHost;
                let mut sw = ShapeWriter;
                let mut ctx = Ctx { wall: Hooks { shape: Some(&mut sw), quantity: None }, host: &mut host, starter_lod: None };
                let r = match s["fn"].as_str().unwrap_or("") {
                    "adopt" => {
                        let guids: Vec<String> = s["guids"].as_array().unwrap().iter().map(&g).collect();
                        wa::adopt_walls_in(w, &guids, s["allowNone"].as_bool().unwrap_or(false), &mut ctx.wall).map(|r| {
                            json!({"id": r.id, "ids": r.ids, "converted": r.converted,
                                "refused": r.refused.iter().map(|x| json!({"guid": x.guid, "name": x.name, "reason": x.reason})).collect::<Vec<_>>()})
                        })
                    }
                    "thick" => thick(w, &mut ctx, &guid(s["wall"].as_u64().unwrap()), s["mm"].as_f64().unwrap()),
                    other => panic!("unknown step {other}"),
                };
                results.push(match r {
                    Ok(v) => json!({"ok": v}),
                    Err(e) => json!({"threw": e.0}),
                });
            }
            Ok(json!({"results": results}))
        });
        n += 1;
    }
    assert!(n > 20, "{n} scenarios");
}

/// `adoptedThickness` without `op`'s frame: `thicker`, then the body of `saveWallAssembly`.
fn thick(w: &mut cc_bim::draw::writer::W<'_>, ctx: &mut Ctx<'_>, guid: &str, mm: f64) -> Result<J, cc_bim::api::JsErr> {
    let recipe = wa::thicker(w, guid, mm)?;
    let r = wo::save_wall_assembly_inner(w, ctx, &recipe, &[guid.to_string()])?;
    Ok(json!({"id": r.id, "ids": r.ids, "typeId": r.type_id, "key": recipe["key"]}))
}
