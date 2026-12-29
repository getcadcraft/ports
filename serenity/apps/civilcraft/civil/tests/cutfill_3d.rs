//! cutfill-3d.js (0.17.0) helpers against the module run under Node.
//! Oracle: `node --import <stub for delaunator and robust-predicates> scratch/cf_oracle.mjs > tests/data/cutfill_3d_oracle.json`
//! (`regionTester` is exported; `outsideOf` and `halfPlane` are private, so their source text is run as it stands in the file).
mod oracle_util;
use cc_civil::cutfill_3d::*;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/cutfill_3d_oracle.json")).unwrap_or(Value::Null)
}
fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().cloned().unwrap_or_default().iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}

#[test]
fn the_region_tester_and_polygon_clipping_match_the_javascript() {
    let o = oracle();
    assert_same(&o["consts"], &json!([EXACT_MAX_TRIANGLES, EXACT_MAX_PIECES, OUTSIDE]), "constants");
    let regions: Vec<Vec<(f64, f64)>> = o["regions"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            r.as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|p| (p["x"].as_f64().unwrap_or(0.0), p["y"].as_f64().unwrap_or(0.0)))
                .collect()
        })
        .collect();
    let rt = region_tester(&regions);
    let got: String = o["pts"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|p| if rt.contains(p[0].as_f64().unwrap_or(0.0), p[1].as_f64().unwrap_or(0.0)) { '1' } else { '0' })
        .collect();
    assert_eq!(o["inside"].as_str().unwrap_or(""), got);
    assert!(!region_tester(&[]).contains(1.0, 1.0));
    for row in o["hp"].as_array().cloned().unwrap_or_default() {
        let p = f64s(&row[0]);
        let got = half_plane(
            &p,
            row[1].as_f64().unwrap_or(0.0),
            row[2].as_f64().unwrap_or(0.0),
            row[3].as_f64().unwrap_or(0.0),
            row[4].as_f64().unwrap_or(0.0),
            row[5].as_bool().unwrap_or(false),
        );
        assert_same(&row[6], &got.map_or(Value::Null, |v| json!(v)), &format!("halfPlane {}", row[0]));
    }
    for row in o["oo"].as_array().cloned().unwrap_or_default() {
        let t = f64s(&row[1]);
        let tri: [f64; 6] = [t[0], t[1], t[2], t[3], t[4], t[5]];
        assert_same(&row[2], &json!(outside_of(&f64s(&row[0]), &tri)), &format!("outsideOf {}", row[0]));
    }
}
