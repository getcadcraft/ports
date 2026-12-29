//! sleeves-model.js 0.17.0 (draw/sleeves_model.rs) and the sleeve rule, run pieces and crossings of mep/structure.js (mep_structure.rs) against the
//! JavaScript: addSleeves / removeSleeves bodies, readSleeves, sleeveSolid, followSleeves (through syncCutters), sleeveRules, sizeByRule and
//! readSleeveRules on a house with a pipe and two ducts crossing its walls and floor. Each scenario runs its steps as ONE change and compares what
//! every step returned or threw and every line that changed. Expected values come from the JavaScript (manifold-3d under node) in
//! data/sleeves_model_oracle.json:
//!   node tests/sleeves_model_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::cutters_geo as cg;
use cc_bim::draw::sleeves_model as sl;
use cc_bim::draw::writer::W;
use cc_bim::mep_model::read_runs;
use cc_bim::mep_structure as st;
use common_e::{edits, f, load, run_op};
use serde_json::{Value as J, json};

fn r9(x: f64) -> f64 {
    (x * 1e9).round() / 1e9
}
fn v3(v: &J) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn num(x: f64) -> J {
    if x.is_finite() { json!(r9(x)) } else { J::Null }
}
fn nums(v: &[f64]) -> J {
    J::Array(v.iter().map(|x| num(*x)).collect())
}
fn rules_json(r: &[st::SleeveRule]) -> J {
    J::Array(r.iter().map(|x| json!({ "system": x.system, "from": num(x.from), "to": x.to.map_or(J::Null, num), "clearance": num(x.clearance), "round": num(x.round) })).collect())
}
fn row(r: &J) -> sl::SleeveRow {
    sl::SleeveRow {
        run: r["run"].as_str().unwrap().to_string(),
        host_id: f(&r["hostId"]),
        cross: st::Crossing {
            at: v3(&r["at"]),
            through: f(&r["through"]),
            s: f(&r["s"]),
            dir: v3(&r["dir"]),
            wd: v3(&r["wd"]),
            part: f(&r["part"]),
        },
    }
}
fn step(w: &mut W<'_>, s: &J, rows: &[J]) -> Result<J, JsErr> {
    Ok(match s["fn"].as_str().unwrap_or("") {
        "add" => {
            let list: Vec<sl::SleeveRow> = s["rows"].as_array().unwrap().iter().map(|i| row(&rows[i.as_u64().unwrap() as usize])).collect();
            let drop: Vec<String> = s["drop"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default();
            let r = sl::add_sleeves_in(w, &list, &drop)?;
            json!({ "added": r.added, "changed": r.changed, "dropped": r.dropped, "skipped": r.skipped.iter().map(|(a, b)| json!({ "run": a, "why": b })).collect::<Vec<_>>(), "n": r.ids.len() })
        }
        "remove" => {
            let which: Vec<usize> = s["which"].as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as usize).collect();
            let have: Vec<String> = sl::read_sleeves(w)?.into_iter().map(|x| x.guid).collect();
            let g: Vec<String> = have.into_iter().enumerate().filter(|(i, _)| which.contains(i)).map(|(_, g)| g).collect();
            json!(sl::remove_sleeves_in(w, &g)?)
        }
        "read" => J::Array(
            sl::read_sleeves(w)?
                .iter()
                .map(|x| {
                    json!({ "guid": "<g>", "run": x.run, "host": x.host, "at": nums(&x.at), "system": x.system, "sizeLabel": x.size_label, "state": x.state, "shape": x.shape,
                        "width": num(x.width), "depth": num(x.depth), "diameter": num(x.diameter), "storey": x.storey, "openings": x.openings, "failed": x.failed })
                })
                .collect(),
        ),
        "sync" => {
            let r = cg::sync_cutters(w)?;
            json!({ "made": r.made, "dropped": r.dropped, "failed": r.failed })
        }
        "setRules" => {
            st::save_sleeve_rules_in(w, &s["rules"])?;
            rules_json(&st::read_sleeve_rules(w))
        }
        "readRules" => rules_json(&st::read_sleeve_rules(w)),
        "cleanRules" => rules_json(&st::sleeve_rules(&s["list"])),
        "sizeRule" => {
            let o = &s["o"];
            let r = st::size_by_rule(o["kind"].as_str().unwrap(), o["system"].as_str().unwrap(), f(&o["insulation"]), (f(&o["outer"]["w"]), f(&o["outer"]["h"])), &st::sleeve_rules(&s["rules"]));
            json!({ "w": num(r.w), "h": num(r.h), "clearance": num(r.clearance), "round": num(r.round), "row": r.row })
        }
        "solid" => {
            let runs = read_runs(w)?;
            let run = runs.iter().find(|r| r.guid == s["run"].as_str().unwrap()).unwrap();
            let c = row(&rows[s["row"].as_u64().unwrap() as usize]).cross;
            let sol = sl::sleeve_solid(run, &c, &st::read_sleeve_rules(w)).unwrap();
            json!({ "shape": sol.shape, "diameter": num(sol.diameter), "width": num(sol.width), "depth": num(sol.depth), "height": num(sol.height), "origin": nums(&sol.origin), "angles": nums(&sol.angles),
                "size": { "w": num(sol.size.w), "h": num(sol.size.h), "clearance": num(sol.size.clearance), "round": num(sol.size.round), "row": sol.size.row } })
        }
        other => return Err(JsErr(format!("step {other}"))),
    })
}

#[test]
fn sleeves_match_the_javascript() {
    let d = load("sleeves_model_oracle.json");
    let rows: Vec<J> = d["rows"].as_array().unwrap().clone();
    for sc in d["scenarios"].as_array().unwrap() {
        let from = if sc["from"] == "base" { d["base"].as_str().unwrap() } else { d["withSleeves"].as_str().unwrap() };
        let text = edits(
            from,
            &sc["edits"]
                .as_array()
                .map_or(J::Null, |a| J::Array(a.iter().map(|e| json!({ "op": "replace", "from": e["from"], "to": e["to"] })).collect())),
        );
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"].clone();
        let rows = rows.clone();
        run_op(text, &want, move |w| {
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &rows) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                })
                .collect();
            Ok(json!({ "results": results }))
        });
    }
}
