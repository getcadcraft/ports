// Oracle test for pens_file (the pens kept in the file, pens.js): the expected values come from the JavaScript
// (node tests/fp19f2_j_oracle.mjs tests/data/fp19f2_j_oracle.json <bimcraft-0.17.0 folder> <scratch dir>), never from the Rust.
mod fp19f_common;
use cc_bim::jsv::{jnum, jstr};
use cc_bim::pens_file as pf;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_j_oracle.json");

fn arr(v: Option<&J>) -> &[J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}
fn nn(v: Option<&J>) -> Option<&J> {
    v.filter(|x| !x.is_null())
}
fn rows(project: i64, r: J) -> J {
    json!([project, "CadCraft_ViewPens", r])
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let ps = nn(a.first());
    let key = a.get(1).and_then(J::as_str).unwrap_or("");
    Some(match name {
        "penText" => jstr(&pf::pen_text(arr(a.first()), nn(a.get(1)))),
        "readViewPens" => J::Array(pf::read_view_pens(ps).into_iter().map(|(k, l)| json!([k, l])).collect()),
        "readViewHands" => J::Array(pf::read_view_hands(ps).into_iter().map(|(k, h)| json!([k, h])).collect()),
        "readView" => pf::read_view(ps, key).unwrap_or(J::Null),
        "setViewPens" => match pf::set_view_pens_rows(ps, key, arr(a.get(2))) {
            Ok(r) => rows(7, r),
            Err(k) => json!({ "$throws": true, "key": k }),
        },
        "setPensIn" => rows(7, pf::set_pens_in_rows(ps, key, arr(a.get(2)))),
        "setViewHand" => match pf::set_view_hand_rows(ps, key, nn(a.get(2))) {
            Ok(r) => rows(7, r),
            Err(k) => json!({ "$throws": true, "key": k }),
        },
        "setHandIn" => rows(7, pf::set_hand_in_rows(ps, key, nn(a.get(2)))),
        "copyViewPensIn" => match pf::copy_view_pens_rows(ps, key, a.get(2).and_then(J::as_str).unwrap_or(""), nn(a.get(3))) {
            Some((r, n)) => json!([jnum(n as f64), rows(7, r)]),
            None => json!([0, null]),
        },
        _ => return None,
    })
}

#[test]
fn fp19f2_j_pens_file() {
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
                    bad.push(e.chars().take(300).collect::<String>());
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
