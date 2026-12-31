//! price-list.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_price_oracle.json):
//!   node tests/oracle_js/fp22_b4_price.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::{jnum, jobj, jstr};
use cc_bim::price_list as pl;
use serde_json::{Value as J, json};
use std::collections::HashMap;

const DOC: &str = include_str!("data/fp22_b4_price_oracle.json");

#[derive(Default)]
struct Mem(HashMap<String, String>);
impl pl::Store for Mem {
    fn get_item(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_item(&mut self, key: &str, value: &str) {
        self.0.insert(key.to_string(), value.to_string());
    }
}

fn table(doc: &J, name: &str) -> Vec<Vec<String>> {
    doc["T"][name]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|r| r.as_array().map(|c| c.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default()
}
fn strings(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}
fn delim(v: &J) -> Option<char> {
    v.as_str().and_then(|s| s.chars().next())
}
fn rows_json(r: (Vec<J>, usize, Vec<J>)) -> J {
    json!({ "rows": r.0, "skipped": r.1, "invalid": r.2 })
}
fn map_of() -> (Vec<String>, usize) {
    (vec!["article".into(), "text".into(), String::new(), "price".into()], 1)
}

fn scenario(doc: &J, name: &str) -> J {
    let mut store = Mem::default();
    let ops: Vec<J> = if name == "many" {
        let mut v: Vec<J> = (0..55).map(|i| json!(["remember", "store", format!("k{i}"), {}])).collect();
        v.extend([json!(["recall", "store", "k0", 4]), json!(["recall", "store", "k5", 4]), json!(["recall", "store", "k54", 4])]);
        v
    } else {
        doc["scenarios"][name].as_array().cloned().unwrap_or_default()
    };
    let mut out: Vec<J> = Vec::new();
    for o in &ops {
        let no_store = o[1] == "nostore";
        match o[0].as_str().unwrap_or("") {
            "remember" => {
                let key = o[2].as_str().unwrap_or("");
                let (roles, first) = if o[3].get("roles").is_some()
                    && o[3].get("first").is_some()
                    && name == "replace"
                    && o[3]["roles"].as_array().is_some_and(|r| r.len() == 1)
                {
                    (strings(&o[3]["roles"]), 0)
                } else {
                    map_of()
                };
                if no_store {
                    pl::remember_mapping(None, key, &roles, first);
                } else {
                    pl::remember_mapping(Some(&mut store), key, &roles, first);
                }
            }
            "recall" => {
                let r = if no_store {
                    pl::recall_mapping(None, o[2].as_str().unwrap_or(""), 4)
                } else {
                    pl::recall_mapping(Some(&store), o[2].as_str().unwrap_or(""), o[3].as_u64().unwrap_or(0) as usize)
                };
                out.push(match r {
                    Some((roles, first)) => {
                        jobj(vec![("roles", J::Array(roles.iter().map(|x| jstr(x)).collect())), ("first", jnum(first as f64))])
                    }
                    None => J::Null,
                });
            }
            "raw" => {
                store.0.insert(pl::STORE_KEY.to_string(), o[1].as_str().unwrap_or("").to_string());
            }
            _ => {}
        }
    }
    out.push(store.0.get(pl::STORE_KEY).map_or(J::Null, |s| jstr(s)));
    J::Array(out)
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let csv = |n: &J| doc["csvs"][n.as_str().unwrap_or("")].as_str().unwrap_or("").to_string();
    Some(Ok(match f {
        "sniffDelimiter" => jstr(&pl::sniff_delimiter(&csv(&a0)).to_string()),
        "parseDelimited" => json!(pl::parse_delimited(&csv(&a0), delim(&a1))),
        "parseDelimitedMany" => {
            let t: String = (0..6000).map(|i| format!("{i},x")).collect::<Vec<_>>().join("\n");
            let r = pl::parse_delimited(&t, Some(','));
            json!({ "n": r.len(), "first": r.first(), "last": r.last() })
        }
        "decimalOf" => jstr(&pl::decimal_of(&strings(&doc["cellsets"][a0.as_str()?])).to_string()),
        "parseNumber" => jnum(pl::parse_number(a0.as_str()?, delim(&a1).unwrap_or('.'))),
        "isNumeric" => J::Bool(pl::is_numeric(a0.as_str()?)),
        "headScore" => jnum(f64::from(pl::head_score(a0.as_str().unwrap_or(""), a1.as_str()?))),
        "unitOf" => jstr(&pl::unit_of(a0.as_str()?)),
        "looksLikeHeader" => J::Bool(pl::looks_like_header(&table(doc, a0.as_str()?))),
        "guessColumns" => pl::guess_columns(&table(doc, a0.as_str()?)).to_json(),
        "headingKey" => jstr(&pl::heading_key(&table(doc, a0.as_str()?), a1.as_u64()? as usize)),
        "buildRows" => {
            let rows = table(doc, a0.as_str()?);
            if a1.is_null() {
                let g = pl::guess_columns(&rows);
                rows_json(pl::build_rows(&rows, &g.roles, g.first))
            } else {
                let roles = strings(&a1["roles"]);
                let first = a1.get("first").and_then(J::as_u64).unwrap_or(0) as usize;
                rows_json(pl::build_rows(&rows, &roles, first))
            }
        }
        "buildRowsBig" => {
            let rows: Vec<Vec<String>> = (0..5100).map(|i| vec![format!("A{i}"), format!("Item {i}"), "m".into(), "1.5".into()]).collect();
            let roles: Vec<String> = ["article", "text", "unit", "price"].iter().map(|s| (*s).to_string()).collect();
            let (r, skipped, invalid) = pl::build_rows(&rows, &roles, 0);
            json!({ "n": r.len(), "skipped": skipped, "invalid": invalid.len(), "first": r.first(), "last": r.last() })
        }
        "mappingScenario" => scenario(doc, a0.as_str()?),
        _ => return None,
    }))
}

#[test]
fn price_list_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 1000, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
