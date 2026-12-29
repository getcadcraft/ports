// Oracle test for the 17 plain-data functions of views-model.js added by slice f3: expected values come from the JavaScript
// (node tests/fp19f3_a_oracle.mjs tests/data/fp19f3_a_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::views_model_pure as vm;
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp19f3_a_oracle.json");

fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| a.iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect())
        .unwrap_or_default()
}
fn obj(m: Map<String, J>) -> J {
    J::Object(m)
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    let nn = |i: usize| a.get(i).filter(|x| !x.is_null());
    Some(match name {
        "ceilingGrid" => {
            let holes: Vec<Vec<[f64; 2]>> = nn(1).and_then(J::as_array).map(|h| h.iter().map(pts).collect()).unwrap_or_default();
            let pat = nn(2).map(|p| (cc_bim::jsv::num(p.get("u")), cc_bim::jsv::num(p.get("v"))));
            json!(vm::ceiling_grid(&pts(a0?), &holes, pat))
        }
        "underlaySegments" => {
            let t: Vec<f64> = a.get(1)?.as_array()?.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
            json!(vm::underlay_segments(a0?, &t))
        }
        "cleanPlanTemplate" => vm::clean_plan_template(a0?.as_str()?, a.get(1)?),
        "placedViewTarget" => vm::placed_view_target(nn(0), a.get(1)?),
        "sheetsOfView" => json!(vm::sheets_of_view(a0?, a.get(1).and_then(J::as_str))),
        "sheetRefOf" => vm::sheet_ref_of(a0?, a.get(1).and_then(J::as_str)).unwrap_or(J::Null),
        "calloutSheetRef" => vm::callout_sheet_ref(a0?.as_str()?, a.get(1)?).unwrap_or(J::Null),
        "sheetExtras" => obj(vm::sheet_extras(a0?)),
        "calloutRoot" => {
            let cs: Vec<J> = a0?.as_array()?.clone();
            let lv: Vec<String> = a.get(2)?.as_array()?.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
            let secs: Option<Vec<String>> =
                nn(3).and_then(J::as_array).map(|s| s.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
            vm::callout_root(&cs, a.get(1)?.as_str()?, &lv, secs.as_deref()).unwrap_or(J::Null)
        }
        "placedTurn" => obj(vm::placed_turn(nn(0))),
        "turnRows" => json!(vm::turn_rows(nn(0)).into_iter().map(|(a, b, c)| json!([a, b, c])).collect::<Vec<_>>()),
        "sunOf" => obj(vm::sun_of(nn(0))),
        "viewportOf" => obj(vm::viewport_of(a0?)),
        "phaseOf" => obj(vm::phase_of(nn(0))),
        "effectiveView" => {
            let tpl: Vec<J> = a.get(1)?.as_array()?.clone();
            vm::effective_view(nn(0), &tpl, a.get(2)?.as_f64()?, a.get(3).and_then(J::as_str))
        }
        "followedCeiling" => {
            let v = a0?;
            vm::followed_ceiling(v, v.get("follow")?, a.get(1)?.as_f64()?)
        }
        _ => return None,
    })
}

#[test]
fn fp19f3_a_views_model_pure() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
