// Oracle test for mass-link.js: expected values come from the JavaScript
// (node tests/fp20b3_mass_oracle.mjs tests/data/fp20b3_mass_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::mass_link as m;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp20b3_mass_oracle.json");
// the storey's world matrix of the oracle: (x, y) → (−y + 500, x − 300), up 100
const WORLD: [f64; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 500.0, -300.0, 100.0, 1.0];

fn arr(v: &J) -> Vec<J> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn pj(v: [f64; 2]) -> J {
    json!([v[0], v[1]])
}
fn ring(v: &J) -> Vec<[f64; 2]> {
    arr(v).iter().map(p).collect()
}

#[test]
fn fp20b3_mass_link() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let refs = doc["refs"].clone();
    let loops = refs["LOOPS"].clone();
    let loops_at =
        |z: f64| -> Vec<Vec<[f64; 2]>> { loops.get(format!("{z}")).map(|l| arr(l).iter().map(ring).collect()).unwrap_or_default() };
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let name = c["fn"].as_str().unwrap_or("");
        let a: Vec<J> = arr(&c["args"])
            .iter()
            .map(|x| match x.get("$ref").and_then(J::as_str) {
                Some(r) => refs[r].clone(),
                None => x.clone(),
            })
            .collect();
        let got: J = match name {
            "compassOf" => json!(m::compass_of(p(&a[0]))),
            "rightOf" => pj(m::right_of(p(&a[0]), p(&a[1]))),
            "centreLine" => {
                let (x, y) = m::centre_line(&ring(&a[0]), a[1].as_u64().unwrap_or(0) as usize, f(&a[2]));
                json!({"a": pj(x), "b": pj(y)})
            }
            "cutLevels" => json!(m::cut_levels(&arr(&a[0]), f(&a[1]["z0"]), f(&a[1]["z1"]))),
            "levelAt" => m::level_at(&arr(&a[0]), f(&a[1])).cloned().unwrap_or(J::Null),
            "findMass" => m::find_mass(&arr(&a[0]), &a[1]).cloned().unwrap_or(J::Null),
            "toWorld" => pj(m::to_world(&WORLD, p(&a[0]))),
            "toStorey" => m::to_storey(&WORLD, p(&a[0])).map_or(J::Null, pj),
            "current" => m::current_of(&a[0], &WORLD),
            "judge" => m::judge(&m::current_of(&a[0], &WORLD), &a[0], &a[1], &arr(&a[2])),
            "judgeFree" => m::judge_free(&m::current_of(&a[0], &WORLD), &a[0], &a[1], &loops_at, &arr(&a[2])),
            "freeMatch" => m::free_match(&a[0], &arr(&a[1])).cloned().unwrap_or(J::Null),
            "freeLine" => {
                let sides = arr(&a[0]);
                let (x, y) = m::free_line(&sides, &a[1], f(&a[2]));
                json!({"a": pj(x), "b": pj(y)})
            }
            "wallEdited" => json!(m::wall_edited(&a[0], &a[1])),
            "outer" => json!(m::outer(&a[0]).iter().map(|q| pj(*q)).collect::<Vec<_>>()),
            "follows" => json!(m::follows_text(a.first().and_then(J::as_str))),
            "sideMatch" => m::side_match(&a[0], &ring(&a[1])).map_or(J::Null, |v| json!(v)),
            "writeLink" => {
                let rows: Vec<J> = m::link_rows(&a[0], &a[1]).into_iter().map(|(k, t, v)| json!([k, t, v])).collect();
                json!([{"id": 77, "name": m::LINK_PSET, "rows": rows}])
            }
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
    assert!(ran > 900, "only {ran} cases ran");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
