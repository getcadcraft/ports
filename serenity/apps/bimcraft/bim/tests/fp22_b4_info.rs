//! project-info.js (BimCraft 0.17.0), the part that stands apart from the open model, against the JavaScript (oracle file
//! data/fp22_b4_info_oracle.json):
//!   node tests/oracle_js/fp22_b4_info.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::{jobj, jstr};
use cc_bim::project_info as pi;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_info_oracle.json");

fn t_of(mode: &str) -> Box<dyn Fn(&str, &str) -> String> {
    match mode {
        "up" => Box::new(|_k, en| en.to_uppercase()),
        "key" => Box::new(|k, _en| format!("[{k}]")),
        _ => Box::new(pi::default_t),
    }
}
fn errs(e: &[pi::InfoErr]) -> J {
    pi::errors_json(e)
}
fn csv_of(doc: &J, name: &str) -> String {
    match name {
        "big" => "x".repeat(400_001),
        "many" => format!("Group,Field,Key,Kind,Value\n{}", "A,T,a.t,text,v\n".repeat(1200)),
        n => doc["csvs"][n].as_str().unwrap_or("").to_string(),
    }
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let info = |v: &J| doc["infos"][v.as_str().unwrap_or("")].clone();
    Some(Ok(match f {
        "checkInfoValue" => match pi::check_info_value(a0.as_str()?, if a1.is_null() { None } else { Some(&a1) }) {
            Ok(v) => json!({ "ok": true, "value": v }),
            Err(e) => json!({ "ok": false, "error": e.to_json() }),
        },
        "cleanCodes" => {
            let mut e = Vec::new();
            let out = pi::clean_codes(Some(&a0), &mut e);
            json!({ "out": out, "errors": errs(&e) })
        }
        "codesText" if !matches!(a0, J::Null | J::Array(_)) && cc_bim::jsv::truthy(Some(&a0)) => {
            return Some(Err("(codes || []).map is not a function".into()));
        }
        "codesText" => jstr(&pi::codes_text(Some(&a0))),
        "readyGroups" => pi::ready_groups(&*t_of(a0.as_str()?)),
        "cleanInfo" => {
            let raw = doc["raws"].get(a0.as_str()?)?;
            let (info, e) = pi::clean_info(raw, &*t_of(a1.as_str()?));
            json!({ "info": info, "errors": errs(&e) })
        }
        "newGroupId" => jstr(&pi::new_group_id(&info(&a0), a1.as_str()?)),
        "newKey" => jstr(&pi::new_key(&info(&a0), a1.as_str()?, a.get(2)?.as_str()?)),
        "infoValue" => pi::info_value(&info(&a0), a1.as_str()?),
        "infoText" => {
            if a.len() > 2 {
                jstr(&pi::info_text(&info(&a0), a1.as_str()?, "Ja", "Nein"))
            } else {
                jstr(&pi::info_text(&info(&a0), a1.as_str()?, "Yes", "No"))
            }
        }
        "infoMap" => {
            if a.len() > 1 {
                pi::info_map(&info(&a0), "Ja", "Nein")
            } else {
                pi::info_map(&info(&a0), "Yes", "No")
            }
        }
        "infoCsv" => jstr(&pi::info_csv(&info(&a0))),
        "readInfoCsv" => {
            let (i, changed, e) = pi::read_info_csv(&csv_of(doc, a0.as_str()?), &info(&a1));
            json!({ "info": i, "changed": changed, "errors": errs(&e) })
        }
        "setNames" => {
            let groups = doc["groupsForNames"].as_array()?.clone();
            let groups = if a0 == "dupids" { vec![jobj(vec![("id", jstr("a")), ("name", jstr("X"))]); 2] } else { groups };
            let foreign: Vec<String> = a1.as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
            J::Array(pi::set_names(&groups, &foreign).into_iter().map(|(k, v)| json!([k, v])).collect())
        }
        "storedValue" => pi::stored_value(a0.as_str()?, &a1),
        "rowOf" => match pi::row_of(&a0) {
            Some((n, t, v)) => json!([n, t, v]),
            None => J::Null,
        },
        _ => return None,
    }))
}

#[test]
fn project_info_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 600, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
