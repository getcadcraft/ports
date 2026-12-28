//! `CrossSection::hull` against the manifold-3d 3.5.4 wasm (Node v26): the hull of the vertices of a cross-section, vertex for
//! vertex (`node tests/cs_hull_oracle.mjs <path to manifold-3d/manifold.js> > tests/cs_hull.json`).

use cc_manifold::{CrossSection, FillRule};
use serde_json::Value;

fn polys(v: &Value) -> Vec<Vec<[f64; 2]>> {
    let num = |x: &Value| x.as_f64().unwrap_or(f64::NAN);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|l| {
                    l.as_array()
                        .map(|p| {
                            p.iter()
                                .map(|q| {
                                    q.as_array()
                                        .map_or([f64::NAN; 2], |c| [c.first().map_or(f64::NAN, num), c.get(1).map_or(f64::NAN, num)])
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn hull_matches_manifold_wasm() {
    let raw = include_str!("cs_hull.json");
    let all: Value = serde_json::from_str(raw).expect("json");
    let mut bad = Vec::new();
    let mut n = 0;
    for c in all.get("cases").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
        let name = c.get("name").and_then(Value::as_str).unwrap_or("?");
        let cs = CrossSection::new(&polys(c.get("loops").unwrap_or(&Value::Null)), FillRule::Positive);
        let got = CrossSection::hull(&[cs]).to_polygons();
        let want = polys(c.get("hull").unwrap_or(&Value::Null));
        if got != want {
            bad.push(format!("{name}: {got:?} != {want:?}"));
        }
        n += 1;
    }
    assert!(bad.is_empty(), "{} of {n} differ: {}", bad.len(), bad.join("\n"));
    assert!(n > 40);
}

#[test]
fn hull_of_few_points_is_empty() {
    assert!(CrossSection::hull_points(&[[0.0, 0.0], [1.0, 1.0]]).is_empty());
}
