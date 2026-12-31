//! curtain/layout.js and curtain-panes.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_curtain_oracle.json):
//!   node tests/oracle_js/fp22_b4_curtain.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::curtain_layout as cl;
use cc_bim::curtain_panes as cp;
use cc_bim::jsv::{jnum, jstr};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_curtain_oracle.json");

fn lines_of(v: &J) -> Vec<cl::Line> {
    v.as_array()
        .map(|a| a.iter().map(|x| cl::Line { at: x["at"].as_f64().unwrap_or(f64::NAN), m: x["m"].as_bool().unwrap_or(false) }).collect())
        .unwrap_or_default()
}
fn lines_json(l: &[cl::Line]) -> J {
    J::Array(l.iter().map(cl::Line::to_json).collect())
}
fn opt(v: &J) -> Option<f64> {
    v.as_f64()
}
fn input(doc: &J, group: &str, name: &str) -> J {
    match (group, name) {
        ("typeInputs", "huge") => jstr(&"x".repeat(400_001)),
        ("typeInputs", "many") => J::Array((0..60).map(|i| json!({ "id": format!("p{i}"), "name": format!("T{i}") })).collect()),
        ("paneInputs", "many") => J::Array((0..2100).map(|i| json!({ "at": [i, i], "type": "solid" })).collect()),
        _ => doc[group][name].clone(),
    }
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    let a3 = a.get(3).cloned().unwrap_or(J::Null);
    let list = |n: &J| lines_of(&doc["lists"][n.as_str().unwrap_or("")]);
    Some(Ok(match f {
        "layoutCurtain" => cl::layout_curtain(&doc["sys"][a0.as_str()?]),
        "cleanLines" => {
            let raw = &doc["rawLists"][a0.as_str()?];
            lines_json(&cl::clean_lines(Some(raw), a1.as_f64()?, a2.as_f64()?, opt(&a3).unwrap_or(cl::TOL)))
        }
        "linesAtSpacing" => lines_json(&cl::lines_at_spacing(a0.as_f64()?, a1.as_f64()?, a2.as_f64().unwrap_or(f64::NAN), jstr_bool(&a3))),
        "addLine" => lines_json(&cl::add_line(&list(&a0), a1.as_f64()?, !matches!(a2, J::Bool(false)))),
        "removeLine" => lines_json(&cl::remove_line(&list(&a0), usize::try_from(a1.as_u64()?).ok()?)),
        "moveLine" => lines_json(&cl::move_line(&list(&a0), usize::try_from(a1.as_u64()?).ok()?, a2.as_f64()?)),
        "setMullions" => lines_json(&cl::set_mullions(&list(&a0), a1.as_bool()?, a2.as_u64().and_then(|x| usize::try_from(x).ok()))),
        "nearestLine" => jnum(cl::nearest_line(&list(&a0), a1.as_f64()?) as f64),
        "linesText" => {
            if a0 == "frac" {
                jstr(&cl::lines_text(&[
                    cl::Line { at: 1234.56789, m: true },
                    cl::Line { at: 0.0004, m: false },
                    cl::Line { at: 1e21, m: true },
                    cl::Line { at: -2.5, m: true },
                ]))
            } else {
                jstr(&cl::lines_text(&list(&a0)))
            }
        }
        "parseLines" => lines_json(&cl::parse_lines(&match &a0 {
            J::Null => String::new(),
            J::String(s) => s.clone(),
            other => cc_bim::jsv::sval(Some(other)),
        })),
        "cleanPaneTypes" => J::Array(cp::clean_pane_types(&input(doc, "typeInputs", a0.as_str()?))),
        "cleanPaneList" => J::Array(cp::clean_pane_list(&input(doc, "paneInputs", a0.as_str()?))),
        "allTypes" => {
            let own: Vec<J> = if a0 == 1 { vec![json!({ "id": "p1", "name": "x" })] } else { vec![] };
            J::Array(cp::all_types(&own))
        }
        "glazed" => J::Bool(cp::glazed(Some(&a0))),
        "panelTypes" => {
            let c = &doc["configs"][a0.as_str()?];
            let layout = cl::layout_curtain(
                &doc["sys"][match a1.as_str()? {
                    "plain" => "plain",
                    "gable" => "gable",
                    _ => "mitreUpto",
                }],
            );
            let panels: Vec<J> = match a2.as_str() {
                Some("cut") => cl::layout_curtain(&doc["sys"]["noBorder"])["panels"].as_array()?.clone(),
                Some("cut2") => cl::layout_curtain(&doc["sys"]["post"])["panels"].as_array()?.clone(),
                _ => layout["panels"].as_array()?.clone(),
            };
            // the plain layout is the one the entries are read in for the 'cut' cases
            let layout = if a2.as_str().is_some() { cl::layout_curtain(&doc["sys"]["plain"]) } else { layout };
            J::Array(cp::panel_types(c, &layout, &panels).into_iter().map(|t| t.unwrap_or(J::Null)).collect())
        }
        _ => return None,
    }))
}

/// A `m` argument as the JavaScript's `!!m` of a value that may be missing (null = not given = the default, true).
fn jstr_bool(v: &J) -> bool {
    match v {
        J::Null => true,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        _ => true,
    }
}

#[test]
fn curtain_layout_and_panes_match_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 300, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
