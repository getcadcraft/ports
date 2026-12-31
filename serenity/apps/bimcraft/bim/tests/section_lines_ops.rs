//! The section-line operations of res-sheets.js (placeElevationMarker, changeSectionLine, removeSectionLines) and element-sheet.js
//! setAxonAngles (0.17.0) against the JavaScript, on the base models. Expected values come from data/section_lines_ops_oracle.json:
//!   node tests/section_lines_ops_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::element_sheet::{read_element_sheets, set_axon_angles};
use cc_bim::draw::resops::{ResOp, read_sections};
use cc_bim::draw::writer::{W, row};
use cc_bim::wapi::P;
use common_e::{close, load, run_op};
use serde_json::{Value as J, json};

fn step(w: &mut W<'_>, s: &J, level: &str, project: f64) -> Result<J, JsErr> {
    Ok(match s["fn"].as_str().unwrap_or("") {
        "place" | "marker" => {
            let mut spec = s["spec"].clone();
            spec["level"] = json!(level);
            let name = if s["fn"] == "place" { "placeSectionLine" } else { "placeElevationMarker" };
            let (_, _, made) = ResOp::new(name, vec![spec]).body(w)?;
            json!({ "guid": made.first().map(|m| m.0.clone()) })
        }
        "change" => json!(ResOp::new("changeSectionLine", vec![s["guid"].clone(), s["ch"].clone()]).body(w)?.1.len()),
        "remove" => json!(ResOp::new("removeSectionLines", vec![s["guids"].clone()]).body(w)?.1.len()),
        "pset" => {
            let rows: Vec<_> = s["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| row(r[0].as_str().unwrap(), r[1].as_str().unwrap(), P::s(r[2].as_str().unwrap())))
                .collect();
            w.upsert_pset(project, s["name"].as_str().unwrap(), &rows)?;
            json!(true)
        }
        "sections" => J::Array(
            read_sections(w)?
                .iter()
                .map(|x| {
                    json!({ "guid": x.guid, "name": x.name, "kind": x.kind, "level": x.level, "a": x.a, "b": x.b, "look": x.look, "depth": x.depth,
                    "points": x.points, "hidden": x.hidden })
                })
                .collect(),
        ),
        "callouts" => {
            let mut k: Vec<String> = w.read_pset_rows(project, "CadCraft_CalloutViews")?.unwrap_or_default().into_iter().map(|r| r.0).collect();
            k.sort();
            json!(k)
        }
        "axon" => set_axon_angles(w, s["id"].as_str().unwrap(), &s["changes"])?,
        "sheets" => J::Array(
            read_element_sheets(w)?
                .iter()
                .map(|r| json!({ "id": r.id, "only": r.only, "title": r.title, "down": r.down, "round": r.round, "parts": r.parts, "axon": r.axon }))
                .collect(),
        ),
        other => panic!("unknown step {other}"),
    })
}

#[test]
fn section_line_operations_and_axon_angles_match_the_javascript() {
    let d = load("section_lines_ops_oracle.json");
    let bases = load("wall_write_bases_oracle.json");
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap().to_string();
        let text = bases["info"][sc["base"].as_str().unwrap()]["text"].as_str().unwrap().to_string();
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"]["result"]["results"].clone();
        run_op(text, &sc["op"], move |w| {
            let st = w.ids("IFCBUILDINGSTOREY")[0];
            let level = w.must(st)?.a("GlobalId").val_str().unwrap_or_default();
            let project = w.ids("IFCPROJECT")[0];
            let mut results: Vec<J> = Vec::new();
            for (i, s) in steps.iter().enumerate() {
                let r = match step(w, s, &level, project) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                };
                close(&r, &want[i], &format!("{name}: step {i} ({})", s["fn"]));
                results.push(r);
            }
            Ok(json!({ "results": results }))
        });
        n += 1;
    }
    assert_eq!(n, 2);
}
