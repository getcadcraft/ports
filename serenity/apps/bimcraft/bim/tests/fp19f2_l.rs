// Oracle test for views_model_pure (plain-data functions of views-model.js): the expected values come from the JavaScript
// (node tests/fp19f2_l_oracle.mjs tests/data/fp19f2_l_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::jsv::num;
use cc_bim::views_model_pure as vm;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_l_oracle.json");

fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    Some(match name {
        "parseViewKey" => vm::parse_view_key(a0.filter(|x| !x.is_null())).unwrap_or(J::Null),
        "checkRange" => {
            let lh = a.get(1).filter(|x| !x.is_null()).map(|x| num(Some(x)));
            match vm::check_range(a0?, lh) {
                Ok(()) => J::Null,
                Err(k) => json!({ "$throws": true, "key": k }),
            }
        }
        "cropOf" => vm::crop_of(a0).map_or(J::Null, |r| json!(r)),
        "calloutsInside" => {
            let cs: Vec<J> = a0?.as_array().cloned().unwrap_or_default();
            json!(vm::callouts_inside(&cs, a.get(1)?.as_str()?))
        }
        "parseChoice" => vm::parse_choice(a0.filter(|x| !x.is_null())),
        _ => return None,
    })
}

#[test]
fn fp19f2_l_views_model_pure() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
