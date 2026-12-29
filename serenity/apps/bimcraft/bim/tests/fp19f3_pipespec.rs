// Oracle test for the fittings table of pipe_specs (mep/pipe-specs.js 0.17.0: e90, teeRun, teeBranch, pairs): expected values come from the
// JavaScript (node tests/fp19f3_pipespec_oracle.mjs tests/data/fp19f3_pipespec_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::pipe_specs::{self as ps, PipeSpec, SpecError, SpecRegistry};
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp19f3_pipespec_oracle.json");

fn fill_json(e: &SpecError) -> J {
    let mut f = Map::new();
    for (k, v) in &e.fill {
        f.insert(k.clone(), J::String(v.clone()));
    }
    json!({ "error": e.key, "fill": f })
}
// the JS fill values are numbers or strings; the Rust ones are text
fn stringify_fill(v: &J) -> J {
    let mut v = v.clone();
    if let Some(f) = v.get_mut("fill").and_then(J::as_object_mut) {
        for x in f.values_mut() {
            if let Some(n) = x.as_f64() {
                *x = J::String(if n.fract() == 0.0 { format!("{}", n as i64) } else { format!("{n}") });
            }
        }
    }
    v
}
fn notes_json(n: &[SpecError]) -> J {
    J::Array(n.iter().map(fill_json).collect())
}
fn specs_of(raws: &[J]) -> Vec<Option<PipeSpec>> {
    raws.iter().map(|r| ps::clean_spec(r).ok()).collect()
}
fn num(x: Option<f64>) -> J {
    x.map_or(J::Null, |v| json!(v))
}

#[test]
fn fp19f3_pipe_spec_fittings_table() {
    let doc: Vec<J> = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut reg = SpecRegistry::new();
    let mut raws: Vec<J> = Vec::new();
    // the raw specs of the 'stamp' / 'bend' cases are those of the 'clean' cases, in order
    for c in &doc {
        if c["fn"] == "clean" {
            raws.push(c["raw"].clone());
        }
    }
    reg.set_model_specs(&raws);
    let all = specs_of(&raws);
    let mut bad: Vec<String> = Vec::new();
    let mut ran = 0usize;
    let mut clean_i = 0usize;
    for (n, c) in doc.iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let got: J = match f {
            "clean" => {
                clean_i += 1;
                match ps::clean_spec(&c["raw"]) {
                    Ok(s) => json!({ "spec": ps::spec_value(&s) }),
                    Err(e) => fill_json(&e),
                }
            }
            "csv" | "elbow" | "tee" | "reducer" => {
                let Ok(s) = ps::clean_spec(&c["raw"]) else {
                    bad.push(format!("case {n}: the raw spec does not clean"));
                    continue;
                };
                let (a, b) = (c["a"].as_str().unwrap_or(""), c["b"].as_str().unwrap_or(""));
                match f {
                    "csv" => json!(ps::spec_to_csv(&s)),
                    "elbow" => num(ps::spec_elbow(&s, a)),
                    "tee" => ps::spec_tee(&s, a, b).map_or(J::Null, |(r, br)| json!({ "run": r, "branch": br })),
                    _ => num(ps::spec_reducer(&s, a, b)),
                }
            }
            "fromcsv" => match ps::spec_from_csv(
                c["csv"].as_str().unwrap_or(""),
                c["unit"].as_str().unwrap_or("mm"),
                c["name"].as_str().unwrap_or(""),
            ) {
                Ok((s, notes)) => json!({ "spec": ps::spec_value(&s), "notes": notes_json(&notes) }),
                Err(e) => fill_json(&e),
            },
            "stamp" => {
                let id = c["id"].as_str().unwrap_or("");
                json!(reg.spec_stamp(id))
            }
            "bend" => json!(reg.spec_bend_radius_of(
                c["id"].as_str().unwrap_or(""),
                c["size"].as_str().unwrap_or(""),
                c["od"].as_f64().unwrap_or(0.0)
            )),
            other => {
                bad.push(format!("case {n}: unknown fn {other}"));
                continue;
            }
        };
        ran += 1;
        let want = stringify_fill(&c["out"]);
        if let Err(e) = fp19f_common::same(&got, &want, &format!("{f}#{n}")) {
            bad.push(e);
        }
    }
    let _ = (clean_i, all);
    assert!(bad.is_empty(), "{} of {ran} differ, first: {:?}", bad.len(), &bad[..bad.len().min(5)]);
    assert!(ran > 1000, "ran {ran}");
}
