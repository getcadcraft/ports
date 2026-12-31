//! spaces-geom.js (BimCraft 0.17.0): the functions the crate lacked, against the JavaScript (oracle file data/fp22_b4_spaces_oracle.json):
//!   node tests/oracle_js/fp22_b4_spaces.mjs tests/data <bimcraft-0.17.0 release folder>
//! `validRoomFormula` is read from the oracle (the strings the JavaScript accepted): the formula engine's room table is not in the crate.
mod fp22_b2_common;
use cc_bim::jsv::{jnum, jstr};
use cc_bim::spaces_geom as sg;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_spaces_oracle.json");

fn poly(v: &J) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| a.iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect())
        .unwrap_or_default()
}
fn pt(v: &J) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN)]
}
fn or_throw(r: Result<J, String>) -> Option<Result<J, String>> {
    Some(r)
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    let a3 = a.get(3).cloned().unwrap_or(J::Null);
    let a4 = a.get(4).cloned().unwrap_or(J::Null);
    let valid: Vec<String> = doc["validFormulas"].as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
    let is_valid = |s: &str| valid.iter().any(|v| v == s);
    let p = |n: &J| poly(&doc["polys"][n.as_str().unwrap_or("")]);
    match f {
        "absArea" => or_throw(Ok(jnum(sg::abs_area(&p(&a0))))),
        "polyPerimeter" => or_throw(Ok(jnum(sg::poly_perimeter(&p(&a0))))),
        "inPoly" => or_throw(Ok(J::Bool(sg::in_poly(pt(&a0), &p(&a1))))),
        "polyInside" => or_throw(Ok(J::Bool(sg::poly_inside(&p(&a0), &p(&a1))))),
        "xAt" => or_throw(Ok(jnum(sg::x_at(&[pt(&a0[0]), pt(&a0[1])], a1.as_f64()?)))),
        "zOverlap" => or_throw(Ok(J::Bool(sg::z_overlap(a0.as_f64()?, a1.as_f64()?, a2.as_f64()?, a3.as_f64()?)))),
        "cleanTagLines" => or_throw(Ok(jstr(&sg::clean_tag_lines(if a0.is_null() { None } else { Some(&a0) }, &is_valid)))),
        "tagLines" => {
            let target = match a0.as_str()? {
                "full" => json!({ "number": "101", "name": "Lobby" }),
                "spaced" => json!({ "number": " 7 ", "name": "  " }),
                "num" => json!({ "number": 12, "name": null }),
                "none" | "nul" | "un" => json!({}),
                _ => return None,
            };
            if a1.as_str() == Some("default") || a1.as_str() == Some("empty") {
                let v = sg::tag_lines(&target, "", "", None, "", &is_valid);
                return or_throw(Ok(json!(v)));
            }
            let second = if a1.is_null() { None } else { Some(&a1) };
            let v = sg::tag_lines(&target, a2.as_str()?, a3.as_str()?, second, a4.as_str()?, &is_valid);
            or_throw(Ok(json!(v)))
        }
        "tagSize" => {
            let lines: Vec<String> = a0.as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
            let num = |v: &J| match v {
                J::Null => f64::NAN,
                J::String(s) => cc_bim::js::str_num(s),
                other => other.as_f64().unwrap_or(f64::NAN),
            };
            let t = sg::tag_size(&lines, num(&a1), num(&a2));
            or_throw(Ok(json!({ "hgt": jnum(t.hgt), "gap": jnum(t.gap), "w": jnum(t.w), "h": jnum(t.h) })))
        }
        "groupContent" => {
            let (members, origin): (Vec<J>, [f64; 2]) = if a1.as_str() == Some("default") {
                (doc["members"].as_array()?.clone(), [0.0, 0.0])
            } else {
                (doc["mem"][a0.as_str()?].as_array()?.clone(), pt(&a1))
            };
            let members = if a1.as_str() == Some("default") { members } else { members };
            or_throw(sg::group_content(&members, origin).map(J::Array))
        }
        "sameContent" => {
            let get = |n: &J| doc["sets"].get(n.as_str().unwrap_or("")).cloned();
            match a0.as_str()? {
                "notarray" => or_throw(Ok(J::Bool(sg::same_content(&json!({}), &json!([]), 0.05)))),
                "notarray2" => or_throw(Ok(J::Bool(sg::same_content(&json!([]), &json!("x"), 0.05)))),
                _ => {
                    let tol = a2.as_f64().unwrap_or(0.05);
                    or_throw(Ok(J::Bool(sg::same_content(&get(&a0)?, &get(&a1)?, tol))))
                }
            }
        }
        "shiftMember" => {
            let m = if a0.is_object() || a0.is_null() { a0.clone() } else { doc["members"][a0.as_u64()? as usize].clone() };
            or_throw(sg::shift_member(&m, a1.as_f64()?, a2.as_f64()?))
        }
        _ => None,
    }
}

#[test]
fn spaces_geom_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 4000, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
