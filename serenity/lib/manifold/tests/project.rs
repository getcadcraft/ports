//! `Manifold::project` against manifold-3d 3.5.4's wasm: `tests/project_oracle.mjs` writes `tests/project.json` (an input mesh and what
//! `project()` returns: its polygons, area and counts); the same mesh goes in here and the contours are compared vertex for vertex.

use cc_manifold::{Manifold, Mesh};
use serde_json::Value;

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}

#[test]
fn project_matches_the_wasm() {
    let cases: Value = serde_json::from_str(include_str!("project.json")).expect("oracle json");
    let mut bad = Vec::new();
    let mut n = 0;
    for c in cases.as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let want_empty = c["isEmpty"].as_bool().unwrap_or(false);
        let vp: Vec<f32> = nums(&c["vp"]).iter().map(|x| *x as f32).collect();
        let tv: Vec<u32> = nums(&c["tv"]).iter().map(|x| *x as u32).collect();
        let m = if vp.is_empty() {
            Manifold::cube([1.0, 1.0, 1.0], false).intersect(&Manifold::cube([1.0, 1.0, 1.0], false).translate([5.0, 5.0, 5.0]))
        } else {
            Manifold::from_mesh(&Mesh::new(c["numProp"].as_u64().unwrap_or(3) as u32, vp, tv)).expect("solid")
        };
        let p = m.project();
        let mut why = Vec::new();
        if p.is_empty() != want_empty {
            why.push(format!("empty {} != {want_empty}", p.is_empty()));
        }
        let want_polys: Vec<Vec<[f64; 2]>> = c["polys"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|r| {
                        r.as_array()
                            .map(|q| {
                                q.iter()
                                    .map(|pt| {
                                        let v = nums(pt);
                                        [v[0], v[1]]
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let got = p.to_polygons();
        if got.len() != want_polys.len() {
            why.push(format!("{} contours != {}", got.len(), want_polys.len()));
        } else {
            for (k, (g, w)) in got.iter().zip(&want_polys).enumerate() {
                if g.len() != w.len() {
                    why.push(format!("contour {k}: {} points != {}", g.len(), w.len()));
                } else if let Some(i) = (0..g.len()).find(|&i| (g[i][0] - w[i][0]).abs() > 1e-9 || (g[i][1] - w[i][1]).abs() > 1e-9) {
                    why.push(format!("contour {k} point {i}: {:?} != {:?}", g[i], w[i]));
                }
            }
        }
        let area = c["area"].as_f64().unwrap_or(f64::NAN);
        if (p.area() - area).abs() > 1e-9 * (1.0 + area.abs()) {
            why.push(format!("area {} != {area}", p.area()));
        }
        if p.num_vert() as f64 != c["numVert"].as_f64().unwrap_or(-1.0)
            || p.num_contour() as f64 != c["numContour"].as_f64().unwrap_or(-1.0)
        {
            why.push(format!("counts {}/{} != {}/{}", p.num_vert(), p.num_contour(), c["numVert"], c["numContour"]));
        }
        if why.is_empty() {
            n += 1;
        } else {
            bad.push(format!("{name}: {}", why.join("; ")));
        }
    }
    assert!(bad.is_empty(), "{n} matched; mismatches:\n{}", bad.join("\n"));
    assert!(n > 50);
}
