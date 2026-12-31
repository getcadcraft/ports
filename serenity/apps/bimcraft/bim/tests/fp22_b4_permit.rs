//! permit-checklist.js (BimCraft 0.17.0), the part that stands apart from the open model, against the JavaScript (oracle file
//! data/fp22_b4_permit_oracle.json):
//!   node tests/oracle_js/fp22_b4_permit.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::{jstr, stringify};
use cc_bim::permit_checklist as pc;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_permit_oracle.json");

fn t(k: &str, p: Option<&J>) -> String {
    match p {
        None => k.to_string(),
        Some(p) => format!("{k}|{}", stringify(p)),
    }
}
fn pack_of(doc: &J, name: &str) -> J {
    let raw = if name == "manyItems" {
        let mut g = doc["packs"]["good"].clone();
        g["items"] = J::Array((0..250).map(|i| json!({ "id": format!("i{i}"), "title": format!("T{i}"), "supplied": true })).collect());
        g
    } else {
        doc["packs"][name].clone()
    };
    raw
}
fn clean_pack(doc: &J, name: &str) -> J {
    pc::clean_checklist(&pack_of(doc, name))["pack"].clone()
}
fn facts_of(doc: &J, name: &str) -> J {
    let f = &doc["factsIn"][name];
    let g = |k: &str| match f.get(k) {
        Some(J::Null) | None => None,
        Some(v) => Some(v),
    };
    // `site: null` is given as null; the others as they are
    pc::model_facts(g("sheets"), g("levels"), g("counts"), g("site"))
}
fn state_of<'a>(doc: &'a J, name: &str) -> Option<&'a J> {
    match doc["states"].get(name) {
        Some(J::Null) | None => None,
        Some(v) => Some(v),
    }
}
fn rows(doc: &J, a: &str, b: &str, c: &str) -> (J, Vec<J>) {
    let pack = clean_pack(doc, a);
    let r = pc::resolve_checklist(&pack, &facts_of(doc, b), state_of(doc, c));
    (pack, r)
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    Some(Ok(match f {
        "cleanChecklist" => pc::clean_checklist(&pack_of(doc, a0.as_str()?)),
        "isUnverified" => J::Bool(pc::is_unverified(&if a0 == "none" { J::Null } else { clean_pack(doc, a0.as_str()?) })),
        "modelFacts" => facts_of(doc, a0.as_str()?),
        "resolveChecklist" => J::Array(rows(doc, a0.as_str()?, a1.as_str()?, a2.as_str()?).1),
        "summary" => pc::summary(&rows(doc, a0.as_str()?, a1.as_str()?, a2.as_str()?).1),
        "cleanState" => {
            let pack = if a0 == "nopack" { None } else { Some(clean_pack(doc, "good")) };
            pc::clean_state(state_of(doc, a1.as_str()?), pack.as_ref())
        }
        "checklistMarkdown" => {
            let (p, r) = rows(doc, a0.as_str()?, a1.as_str()?, a2.as_str()?);
            jstr(&pc::checklist_markdown(&p, &r, &t))
        }
        "checklistCsv" => {
            let (p, r) = rows(doc, a0.as_str()?, a1.as_str()?, a2.as_str()?);
            jstr(&pc::checklist_csv(&p, &r, &t))
        }
        "hintText" => {
            let hint = if a0.is_null() { json!({}) } else { json!({ "hint": a0 }) };
            jstr(&pc::hint_text(&hint, &t))
        }
        "byText" => jstr(&pc::by_text(&a0, &t)),
        _ => return None,
    }))
}

#[test]
fn permit_checklist_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 190, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
