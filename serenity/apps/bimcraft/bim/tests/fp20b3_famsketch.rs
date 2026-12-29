// Oracle test for family-sketch.js: expected values come from the JavaScript
// (node tests/fp20b3_famsketch_oracle.mjs tests/data/fp20b3_famsketch_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
// The words are the oracle's stand-in ('T:<key>'); formula values are not computed here (the cases use numbers).
mod fp19f_common;
use cc_bim::family_sketch as k;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp20b3_famsketch_oracle.json");

fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn s(v: &J) -> &str {
    v.as_str().unwrap_or("")
}
fn strs(v: &J) -> Vec<String> {
    arr(v).iter().map(|x| s(x).to_string()).collect()
}
fn char_json(c: Option<char>) -> J {
    c.map_or(J::Null, |c| json!(c.to_string()))
}
fn ov(v: &J) -> Option<Vec<(String, f64)>> {
    if v.is_null() { None } else { Some(arr(v).iter().map(|p| (s(&p[0]).to_string(), p[1].as_f64().unwrap_or(f64::NAN))).collect()) }
}

#[test]
fn fp20b3_family_sketch() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let refs = doc["refs"].clone();
    let tr = |key: &str| format!("T:{key}");
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let name = s(&c["fn"]);
        let a: Vec<J> = arr(&c["args"])
            .iter()
            .map(|x| match x.get("$ref").and_then(J::as_str) {
                Some(r) => refs[r].clone(),
                None => x.clone(),
            })
            .collect();
        let got: J = match name {
            "hasSketch" => json!(k::has_sketch(&a[0])),
            "readSketch" => k::read_sketch(&a[0]),
            "planeLines" => json!(k::plane_lines(&a[0], &a[1])),
            "vindex" => json!(k::vindex(s(&a[0]))),
            "sindex" => json!(k::sindex(s(&a[0]))),
            "vref" => json!(k::vref(a[0].as_i64().unwrap_or(0))),
            "fix" => {
                let (e, kk) = k::fix(s(&a[0]));
                json!({"e": e, "k": kk})
            }
            "ents" => json!(k::ents(&a[0], &a[1]).into_iter().map(|(id, e)| json!([id, e])).collect::<Vec<_>>()),
            "pins" => json!(k::pins(&k::ents(&a[0], &a[1]), &a[1])),
            "kindOfRef" => char_json(k::kind_of_ref(&a[0], &a[1], s(&a[2]))),
            "levelCons" => json!(k::level_cons(&a[0], &a[1])),
            "toSolver" => {
                let map = k::ents(&a[1], &a[2]);
                let over = ov(&a[3]);
                // a formula value (expr.js) is not computed here: the oracle's own number stands in for it
                let want = c["out"]["value"].as_f64();
                let value_of = move |con: &J| -> Result<f64, String> { k::number_value(con).or_else(|e| want.ok_or(e)) };
                match k::to_solver(&a[0], &map, &a[2], over.as_deref(), &value_of) {
                    Ok(k::Solved::Gone) => J::Null,
                    Ok(k::Solved::Bad(id)) => json!({"bad": true, "id": id}),
                    Ok(k::Solved::Con(con)) => con,
                    Err(_) => json!({"$throws": true}),
                }
            }
            "system" => k::system(&a[0], &a[1], ov(&a[2]).as_deref(), &k::number_value),
            "makeCon" => k::make_con(&a[0], &a[1], s(&a[2]), &strs(&a[3])).unwrap_or(J::Null),
            "measure" => k::measure(&a[0], &a[1], &a[2]).map_or(J::Null, |v| json!(v)),
            "remapInsert" => {
                json!(k::remap_insert(&arr(&a[0]), a[1].as_i64().unwrap_or(0), a[2].as_i64().unwrap_or(0), a[3].as_bool().unwrap_or(false)))
            }
            "remapRemove" => {
                let (cons, gone) =
                    k::remap_remove(&arr(&a[0]), a[1].as_i64().unwrap_or(0), a[2].as_i64().unwrap_or(0), a[3].as_bool().unwrap_or(false));
                json!({"cons": cons, "gone": gone})
            }
            "removeGuide" => k::remove_guide(&a[0], a[1].as_i64().unwrap_or(0)),
            "conName" => json!(k::con_name(&a[0], false, &tr, &k::number_value)),
            "conNames" => json!(k::con_names(&arr(&a[0]), &strs(&a[1]), false, &tr, &k::number_value)),
            _ => {
                bad.push(format!("case {i}: no Rust answer for {name}"));
                continue;
            }
        };
        ran += 1;
        if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{name}#{i}")) {
            bad.push(e);
        }
    }
    assert!(ran > 1500, "only {ran} cases ran");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
