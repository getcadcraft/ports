// Oracle test for view_filters (the rule logic of view-filters.js): the expected values come from the JavaScript
// (node tests/fp19f2_k_oracle.mjs tests/data/fp19f2_k_oracle.json <bimcraft-0.17.0 folder> <scratch dir>), never from the Rust.
mod fp19f_common;
use std::collections::HashSet;

use cc_bim::jsv::{jnum, jstr, num};
use cc_bim::view_filters as vf;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_k_oracle.json");

fn nn(v: Option<&J>) -> Option<&J> {
    v.filter(|x| !x.is_null())
}
fn rules_of(v: Option<&J>) -> Vec<J> {
    v.and_then(J::as_array).cloned().unwrap_or_default()
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    Some(match name {
        "isFilterKey" => J::Bool(vf::is_filter_key(a0.filter(|x| !x.is_null()).or(a0).filter(|x| !x.is_null()))),
        "tplKey" => jstr(&vf::tpl_key(a0.unwrap_or(&J::Null))),
        "cleanRules" => J::Array(vf::clean_rules(a0)),
        "matchRule" => {
            let o = a0?;
            let v = if o.get("undef").is_some() { None } else { o.get("v") };
            J::Bool(vf::match_rule(v, a.get(1)?))
        }
        "resolveFilters" => {
            let table = |id: i64, f: &str| -> Option<J> {
                let t: J = json!({ "1": { "A": "red", "B": 5 }, "2": { "A": "Blue", "B": 12 }, "3": { "A": "", "B": 7.5 }, "4": { "B": "x" }, "5": { "A": "redish", "B": 0 }, "6": {} });
                t.get(id.to_string())?.get(f).cloned()
            };
            let rules = rules_of(a.get(1));
            let r = vf::resolve_filters(&[1, 2, 3, 4, 5, 6], num(a0) as i64, &|f, id| table(id, f), &rules);
            if a.get(1).is_some_and(J::is_null) {
                // `rules` null: nothing is on, so nothing is listed
                return Some(json!({ "colorOf": [], "hidden": [], "hits": [] }));
            }
            r
        }
        "readViewFilters" => J::Array(vf::read_view_filters(nn(a0)).into_iter().map(|(k, l)| json!([k, l])).collect()),
        "copyFiltersIn" => {
            let (from, to) = (a.get(1).and_then(J::as_str)?, a.get(2).and_then(J::as_str)?);
            match vf::copy_filters_rows(nn(a0), from, to) {
                Some(r) => json!([1, [7, "CadCraft_ViewFilters", r]]),
                None => json!([0, null]),
            }
        }
        "setFiltersIn" => match vf::set_filters_rows(a0.and_then(J::as_str)?, nn(a.get(1))) {
            Ok(r) => json!([7, "CadCraft_ViewFilters", r]),
            Err(k) => json!({ "$throws": true, "key": k }),
        },
        "effectiveFilters" => {
            let map = vec![
                (
                    "tpl:Floor".to_string(),
                    rules_of(Some(
                        &json!([{ "name": "n", "field": "Wall.FireRating", "test": "is", "value": "60", "color": "#AABBCC", "hidden": false }]),
                    )),
                ),
                (
                    "3d".to_string(),
                    rules_of(Some(
                        &json!([{ "name": "n", "field": "Wall.FireRating", "test": "lt", "value": "60", "color": "#AABBCC", "hidden": false }]),
                    )),
                ),
                (
                    "plan:ABCDEFGHIJKLMNOPQRSTUV".to_string(),
                    rules_of(Some(
                        &json!([{ "name": "n", "field": "Wall.FireRating", "test": "is", "value": "60", "color": null, "hidden": true }]),
                    )),
                ),
            ];
            vf::effective_filters(&map, a0.and_then(J::as_str)?, nn(a.get(1)))
        }
        "withoutKeys" => {
            let keys: HashSet<i64> = a.get(1)?.as_array()?.iter().map(|k| num(Some(k)) as i64).collect();
            vf::without_keys(a0?, &keys)
        }
        _ => return None,
    })
}

#[test]
fn fp19f2_k_view_filters() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut bad = vec![];
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|a| match a.get("$fx").and_then(J::as_str) {
                Some(n) => doc["fixtures"][n].clone(),
                None => a,
            })
            .collect();
        match run(f, &args) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{f}#{i}")) {
                    bad.push(format!(
                        "{} (args {})",
                        e.chars().take(200).collect::<String>(),
                        serde_json::to_string(&args).unwrap_or_default().chars().take(160).collect::<String>()
                    ));
                }
            }
        }
    }
    let _ = jnum(0.0);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
