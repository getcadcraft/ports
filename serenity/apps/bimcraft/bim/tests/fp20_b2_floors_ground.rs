//! model-floors.js (BimCraft 0.17.0): groundSamples, groundUnder, edgeBands, gapUnderCorner. Expected values come from the JavaScript,
//! recorded in data/fp20_b2_floors_ground_oracle.json by:
//!   node tests/fp20_b2_floors_ground_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::model_floors_ground as mg;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect()
}
/// the ground lookups of the oracle, by the same formulas
fn ground(name: &str) -> Box<dyn Fn(f64, f64) -> Option<f64>> {
    match name {
        "plane" => Box::new(|x, y| Some(0.001 * x + 0.0005 * y + 120.0)),
        "flat" => Box::new(|_, _| Some(250.0)),
        "hole" => Box::new(|x, _| if x > 2500.0 { None } else { Some(0.002 * x) }),
        "nan" => Box::new(|_, y| if y > 1000.0 { Some(f64::NAN) } else { Some(7.0 + y / 100.0) }),
        "none" => Box::new(|_, _| None),
        "hill" => Box::new(|x, y| Some(500.0 - (x - 2000.0).hypot(y - 1500.0) / 10.0)),
        "centre_out" => Box::new(|x, y| if (x - 1500.0).hypot(y - 1000.0) < 400.0 { None } else { Some(100.0 + x / 50.0) }),
        n => panic!("{n}"),
    }
}

#[test]
fn the_ground_is_sampled_and_read_as_the_javascript_does() {
    let d = load("fp20_b2_floors_ground_oracle.json");
    for s in d["samples"].as_array().unwrap() {
        assert!(s["threw"].is_null());
        close(&json!(mg::ground_samples(&pts(&s["points"]))), &s["result"], &format!("samples {}", s["points"]));
    }
    let mut found = 0;
    for u in d["under"].as_array().unwrap() {
        let g = ground(u["ground"].as_str().unwrap());
        let got = mg::ground_under(&pts(&u["points"]), u["measure"].as_str().unwrap_or("undefined"), &*g);
        found += usize::from(got.is_some());
        close(&got.map_or(J::Null, |z| json!(z)), &u["result"], &format!("under {} {} {}", u["points"], u["ground"], u["measure"]));
    }
    assert!(found > 100);
}

#[test]
fn edge_bands_and_gaps_match_the_javascript() {
    let d = load("fp20_b2_floors_ground_oracle.json");
    for b in d["bands"].as_array().unwrap() {
        let fa = (!b["fa"].is_null() && b["undef"] != true).then(|| mg::FloorArea {
            host_top: b["fa"]["hostTop"].as_f64().unwrap_or(f64::NAN),
            host_bottom: b["fa"]["hostBottom"].as_f64().unwrap_or(f64::NAN),
        });
        close(
            &json!(mg::edge_bands(fa.as_ref(), b["offset"].as_f64().unwrap(), b["thickness"].as_f64().unwrap())),
            &b["result"],
            &format!("bands {b}"),
        );
    }
    // no ground (tin.js not loaded): null
    for g in d["gap"].as_array().unwrap() {
        assert!(g["result"].is_null());
        assert_eq!(mg::gap_under_corner(None, &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], 0.0, 150.0), None);
    }
    // with a ground the gap is the underside minus the lowest height under a corner
    let g = ground("plane");
    let gap = mg::gap_under_corner(Some(&*g), &[[0.0, 0.0], [3000.0, 0.0], [3000.0, 2000.0], [0.0, 2000.0]], 200.0, 150.0).unwrap();
    assert!((gap - (200.0 - 150.0 - 120.0)).abs() < 1e-9);
}
