// Oracle test for model-beams.js (the pure parts): expected values from the JavaScript
// (node tests/fp20b3_beams_oracle.mjs tests/data/fp20b3_beams_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::model_beams as b;
use serde_json::{Value as J, json};
use std::collections::HashMap;

fn p2(v: &J) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN)]
}
fn pieces(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(p2).collect()).unwrap_or_default()
}

#[test]
fn fp20b3_model_beams() {
    let doc: J = serde_json::from_str(include_str!("data/fp20b3_beams_oracle.json")).expect("JSON");
    let mut n = 0;
    for (i, c) in doc.as_array().expect("cases").iter().enumerate() {
        let a = &c["args"];
        let got = match c["fn"].as_str().unwrap_or("") {
            "beamTrueLen" => json!(b::beam_true_len(a[0].as_f64().unwrap_or(f64::NAN), a[1].as_f64().unwrap_or(0.0))),
            "beamArcPoints" => json!(b::beam_arc_points(p2(&a[0]), p2(&a[1]), a[2].as_f64().unwrap_or(f64::NAN))),
            "isCut" => json!(b::is_cut(&pieces(&a[0]), a[1].as_f64().unwrap_or(0.0))),
            "piecesText" => {
                let unit = a[2].as_f64().unwrap_or(1.0);
                json!(b::pieces_text(&move |v| v / unit, &pieces(&a[0]), a[1].as_f64().unwrap_or(0.0)))
            }
            "readBeamCuts" => {
                let (cut, gap) = b::read_beam_cuts(if a[0].is_null() { None } else { Some(&a[0]) }, a[1].as_f64().unwrap_or(1.0));
                json!({"cut": cut, "gap": gap})
            }
            other => panic!("no Rust answer for {other}"),
        };
        fp19f_common::same(&c["out"], &got, &format!("case {i} {}", c["fn"])).expect("same as the JavaScript");
        n += 1;
    }
    assert!(n > 60);
    // partStoreys: the assembly's storey goes to its parts (no JavaScript oracle: it needs a model; checked by hand against the source)
    let so = HashMap::from([(10, 1), (11, 2)]);
    let m = b::part_storeys(&[(10, vec![100, 101]), (12, vec![102]), (11, vec![101])], &so);
    assert_eq!(m.get(&100), Some(&1));
    assert_eq!(m.get(&101), Some(&2));
    assert_eq!(m.get(&102), None);
}
