//! readDesign (design-features.js, 0.17.0) as part.js reads a part: the 0.17 fields of extrude, hole, chamfer, fillet and sweep,
//! and readPart's revolve (start, thin wall, end, keepRemoved).
//!   node tests/read_design_oracle.mjs <app dir> tests/data/read_design_oracle.json

mod fp19b;

use cc_part::jv;
use cc_part::part::read_part;
use cc_part::readers::{Ctx, read_design};
use fp19b::replay;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/read_design_oracle.json");

#[test]
fn read_design_matches_js() {
    let (seen, bad) = replay(DATA, &|f, i| {
        Some(match f {
            "readDesign" => {
                let ctx = i.get("ctx")?;
                let ids: HashSet<String> = jv::arr(ctx.get("ids")).iter().map(|x| cc_part::js::str_of(Some(x))).collect();
                let types: HashMap<String, String> = jv::arr(ctx.get("types"))
                    .iter()
                    .map(|p| {
                        let a = jv::arr(Some(p));
                        (cc_part::js::str_of(a.first()), cc_part::js::str_of(a.get(1)))
                    })
                    .collect();
                let c = Ctx { ids: &ids, types: &types, any_id: false };
                let mut g = i.get("g")?.clone();
                match read_design(i.get("f")?, &mut g, &c) {
                    Ok(handled) => jv::obj(vec![("handled", handled.into()), ("g", g)]),
                    Err(e) => jv::obj(vec![("error", e.into())]),
                }
            }
            "readPart" => match read_part(i) {
                Ok(p) => {
                    let feats: Vec<Value> = jv::arr(p.get("features"))
                        .iter()
                        .map(|x| {
                            let mut x = x.clone();
                            if jv::is_str(x.get("type"), "sketch") {
                                jv::set(&mut x, "sketch", "sk".into());
                            }
                            x
                        })
                        .collect();
                    jv::obj(vec![("features", Value::Array(feats))])
                }
                Err(e) => jv::obj(vec![("error", e.into())]),
            },
            _ => return None,
        })
    });
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 270);
}
