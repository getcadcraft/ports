//! joins-model.js 0.17.0, the mesh side: meet, touchingPairs, addJoins, switchJoins, removeJoins, syncJoins, unsyncJoins, joinOpenings and joinCuts
//! (draw/joins_geo.rs on the Rust mesh and boolean engine) against the JavaScript on a house of four walls and a floor that overlaps their feet.
//! Each scenario runs its steps as ONE change and compares what every step returned or threw and every line that changed, the keys of the
//! openings included. Expected values come from the JavaScript (manifold-3d 3.5.4 under node) in data/joins_sync_oracle.json:
//!   node tests/joins_sync_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::cutters_geo::{self as cg, CutterSpec};
use cc_bim::draw::joins_geo as jg;
use cc_bim::draw::joins_model as jm;
use cc_bim::draw::levels::read_levels;
use cc_bim::draw::writer::W;
use common_e::{load, run_op};
use serde_json::{Value as J, json};

fn r9(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}
fn guid(info: &J, i: &J) -> String {
    info["elements"][i.as_u64().unwrap_or(999) as usize]["guid"].as_str().unwrap_or("").to_string()
}
fn pairs(s: &J, info: &J) -> Vec<(String, String)> {
    s["pairs"].as_array().unwrap().iter().map(|p| (guid(info, &p[0]), guid(info, &p[1]))).collect()
}
fn step(w: &mut W<'_>, s: &J, info: &J) -> Result<J, JsErr> {
    Ok(match s["fn"].as_str().unwrap_or("") {
        "read" => J::Array(jm::read_joins(w)?.iter().map(|j| json!({ "a": j.a, "b": j.b, "wins": j.wins })).collect()),
        "touching" => {
            let of: Vec<String> = s["of"].as_array().unwrap().iter().map(|i| guid(info, i)).collect();
            J::Array(jg::touching_pairs(w, &of)?.iter().map(|(a, b)| json!([a, b])).collect())
        }
        "meet" => {
            let e = jm::join_elements(w)?;
            let (a, b) = (guid(info, &s["a"]), guid(info, &s["b"]));
            let x = e.iter().find(|x| x.guid == a).cloned().unwrap();
            let y = e.iter().find(|x| x.guid == b).cloned().unwrap();
            json!(jg::meet(w, &x, &y, &mut Default::default())?)
        }
        "add" => {
            let (made, refused) = jg::add_joins(w, &pairs(s, info))?;
            json!({ "made": made, "refused": refused })
        }
        "switch" => json!(jm::switch_joins(w, &pairs(s, info))?),
        "remove" => json!(jm::remove_joins(w, &pairs(s, info))?),
        "sync" => {
            let r = jg::sync_joins(w)?;
            json!({ "made": r.made, "kept": r.kept, "dropped": r.dropped })
        }
        "unsync" => {
            jg::unsync_joins(w)?;
            json!({ "ok": 1 })
        }
        "openings" => J::Array(
            jg::join_openings(w)?
                .iter()
                .map(|o| json!({ "winner": o.winner, "loser": o.loser, "volume": r9(o.volume), "area": r9(o.area), "layers": o.layers.iter().map(|v| r9(*v)).collect::<Vec<_>>(), "key": o.key }))
                .collect(),
        ),
        "cuts" => J::Array(jg::join_cuts(w)?.iter().map(|(_, c)| json!({ "volume": r9(c.volume), "area": r9(c.area), "layers": c.layers.iter().map(|v| r9(*v)).collect::<Vec<_>>() })).collect()),
        "cutter" => {
            let st = read_levels(w)?.first().and_then(|l| l.guid.clone()).unwrap_or_default();
            cg::add_cutter(
                w,
                &CutterSpec { shape: Some("box".into()), width: 600.0, depth: 800.0, height: 1000.0, storey: st, origin: Some([3000.0, 0.0, 0.0]), angles: Some([0.0; 3]), ..CutterSpec::default() },
            )?;
            cg::sync_cutters(w)?;
            json!({ "ok": 1 })
        }
        other => return Err(JsErr(format!("step {other}"))),
    })
}

#[test]
fn joins_sync_matches_the_javascript() {
    let d = load("joins_sync_oracle.json");
    let base = d["base"].as_str().unwrap().to_string();
    for sc in d["scenarios"].as_array().unwrap() {
        let steps = sc["steps"].as_array().unwrap().clone();
        let info = d["info"].clone();
        let want = sc["op"].clone();
        run_op(base.clone(), &want, move |w| {
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &info) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                })
                .collect();
            Ok(json!({ "results": results }))
        });
    }
}
