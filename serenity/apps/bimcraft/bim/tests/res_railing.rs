//! res-railing.js 0.17 (draw/res_railing.rs) against the JavaScript: the square railing, a railing built to a railing type, a drawn profile for the rail,
//! placeRailing, changeRailing (height, base, path, kind, type, own settings, Save as type, profile), readRailings, specOfRailing, moveRailingIn,
//! xformRailingIn, syncRailings and removeRailings. Each scenario runs its steps as ONE change on a copy of the `open` base model and compares what every
//! step returned or threw and every line that changed; the JavaScript steps are the bodies of the ops (a scratch copy of the module with `op` the
//! identity). GlobalIds come from the seeded stream (mulberry32, seed 1) both sides draw alike. Expected values come from the JavaScript, in
//! data/res_railing_oracle.json:
//!   node tests/res_railing_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::res_railing as rr;
use cc_bim::draw::writer::W;
use common_e::{close, load, run_op};
use serde_json::{Value as J, json};

fn view(r: &rr::Railing) -> J {
    json!({ "guid": r.guid, "level": r.level, "points": r.points, "height": r.height, "base": r.base, "kind": r.kind, "profileId": r.profile_id,
        "spec": r.spec.as_ref().map_or(J::Null, |s| s.to_json()), "typeId": r.type_id, "gap": r.gap, "hasStorey": r.storey.is_some() })
}
fn step(w: &mut W<'_>, s: &J, levels: &[String], res: &[J]) -> Result<J, JsErr> {
    let g = |s: &J| res.get(s["ref"].as_u64().unwrap_or(0) as usize).and_then(|r| r["ok"]["guid"].as_str()).unwrap_or("").to_string();
    Ok(match s["fn"].as_str().unwrap_or("") {
        "place" => {
            let mut spec = s["spec"].clone();
            let lv = match s.get("levelGuid").and_then(J::as_str) {
                Some(l) => l.to_string(),
                None => levels[s["level"].as_u64().unwrap_or(0) as usize].clone(),
            };
            spec["level"] = json!(lv);
            let p = rr::place_from_json(&spec)?;
            let (id, guid) = rr::place_railing_in(w, &p)?;
            json!({ "id": id, "guid": guid })
        }
        "read" => J::Array(rr::read_railings(w)?.iter().map(view).collect()),
        "change" => json!({ "id": rr::change_railing_in(w, &g(s), &s["ch"])? }),
        "move" => json!(rr::move_railing_in(w, &g(s), s["dx"].as_f64().unwrap(), s["dy"].as_f64().unwrap())?),
        "xform" => {
            let (id, guid) = rr::xform_railing_in(w, &g(s), &|p| [-p[0] + 100.0, p[1] * 2.0], s.get("newGuid").and_then(J::as_str))?;
            json!({ "id": id, "guid": guid })
        }
        "sync" => json!(rr::sync_railings(w)?),
        "remove" => {
            let gl: Vec<String> = s["refs"].as_array().unwrap().iter().map(|r| g(&json!({ "ref": r }))).collect();
            rr::remove_railings_in(w, &gl)?;
            json!({ "id": null, "ids": [] })
        }
        "specOf" => {
            let guid = g(s);
            let r = rr::read_railings(w)?
                .into_iter()
                .find(|x| x.guid == guid)
                .ok_or_else(|| JsErr("Cannot read properties of undefined (reading 'spec')".into()))?;
            rr::spec_of_railing(&r, s.get("name").and_then(J::as_str).unwrap_or("")).map_or(J::Null, |x| x.to_json())
        }
        other => panic!("unknown step {other}"),
    })
}

#[test]
fn railings_match_the_javascript() {
    let d = load("res_railing_oracle.json");
    let text = load("wall_write_bases_oracle.json")["info"]["open"]["text"].as_str().unwrap().to_string();
    let levels: Vec<String> = d["levels"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap().to_string();
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"]["result"]["results"].clone();
        let levels = levels.clone();
        run_op(text.clone(), &sc["op"], move |w| {
            let mut results: Vec<J> = Vec::new();
            for s in &steps {
                let r = match step(w, s, &levels, &results) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                };
                results.push(r);
            }
            for (i, r) in results.iter().enumerate() {
                close(r, &want[i], &format!("{name}: step {i} ({})", steps[i]["fn"]));
            }
            Ok(json!({ "results": results }))
        });
    }
}
