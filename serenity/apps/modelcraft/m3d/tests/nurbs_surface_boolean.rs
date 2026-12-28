//! JS-oracle test for `cc_m3d::nurbs_solid::surface_boolean` (solid.js `surfaceBoolean`, the surface path of `boolean()`): a box with
//! a bumped free-form top against plain boxes, forced onto the surface path. Expected values are Node output
//! (`data/nurbs_surface_boolean_oracle.json`), made with
//!   node oracle_sboolrow.mjs > tests/data/nurbs_surface_boolean_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js` (with `step.js` loaded, so the solids carry exact topology) and calls
//! `boolean(null, doc, a, b, op, { method: 'surface' })`. A refusal of the surface path is JS's `bool_engine` error naming
//! `surfaceWhy`; here it is `SurfaceBool::Why`. Input documents are the JS documents written with `toJSON` and read back by
//! `nurbs_doc::from_json`. Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_doc::{self as dc, CAPS, Doc};
use cc_m3d::nurbs_solid::{self as sol, BoolOpts, SurfaceBool};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_surface_boolean_oracle.json");

fn doc_of(v: &Value) -> Doc {
    dc::from_json(&v.to_string(), &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn dump(d: &Doc) -> Value {
    json!({
        "items": d.items.iter().filter_map(|i| i.surface().map(|s| json!({ "id": i.id, "name": i.name, "nu": s.cvs.len(),
            "sum": s.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>(), "trim": i.trim.is_some(), "color": i.color, "layer": i.layer }))).collect::<Vec<_>>(),
        "solids": sol::solids(d).iter().map(|b| json!({ "id": b.id, "name": b.name, "faces": b.faces, "brep": b.brep.is_some(),
            "tol": b.brep.as_ref().and_then(|x| x.tol), "nfaces": b.brep.as_ref().map(|x| x.faces.len()), "nedges": b.brep.as_ref().map(|x| x.edges.len()) })).collect::<Vec<_>>(),
    })
}

#[test]
fn surface_boolean_matches_js() {
    let w = parse(ORACLE);
    let (mut done, mut refused, mut errors) = (0, 0, 0);
    for c in list(&w["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let doc = doc_of(&c["doc"]);
        let o = BoolOpts {
            keep: c["o"]["keep"].as_bool().unwrap_or(false),
            name: c["o"]["name"].as_str().unwrap_or("").to_string(),
            verify: c["o"]["verify"].as_bool().unwrap_or(true),
            edge_tol: c["o"]["edgeTol"].as_f64(),
            exact_why: Some("forced_surface".into()),
            ..BoolOpts::default()
        };
        let r = &c["r"];
        let got =
            sol::surface_boolean(&doc, c["a"].as_str().unwrap_or(""), c["b"].as_str().unwrap_or(""), c["op"].as_str().unwrap_or(""), &o);
        match got {
            Ok(SurfaceBool::Done { doc: d, id, report }) => {
                let want = &r["ok"];
                assert!(want.is_object(), "{name}: JS did not finish: {r}");
                let rep = json!({ "op": report.op, "tol": report.tol, "method": report.method, "exactWhy": report.exact_why, "faces": report.faces,
                    "triangles": report.triangles, "volume": report.volume, "area": report.area, "centroid": report.centroid, "edgeTol": report.edge_tol,
                    "edgeDev": report.edge_dev, "fittedEdges": report.fitted_edges, "pointTol": report.point_tol,
                    "stats": { "pairs": report.stats.pairs, "curves": report.stats.curves, "pieces": report.stats.pieces, "fitted": report.stats.fitted,
                        "exactEdges": report.stats.exact_edges, "dev": report.stats.dev, "rays": report.stats.rays },
                    "closedAgain": report.closed_again, "openAgain": report.open_again, "volumeAgain": report.volume_again, "size": report.size,
                    "edges": report.edges, "vertices": report.vertices, "loops": report.loops, "shells": report.shells, "genus": report.genus });
                same(&format!("{name} doc"), &dump(&d), &want["doc"]);
                assert_eq!(id, want["id"].as_str().unwrap_or(""), "{name}: id");
                let mut wrep = json!({});
                for k in rep.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                    wrep[&k] = want["report"][&k].clone();
                }
                same(&format!("{name} report"), &rep, &wrep);
                done += 1;
            }
            Ok(SurfaceBool::Why { why, .. }) => {
                assert_eq!(r["err"].as_str(), Some("nurbs.err.bool_engine"), "{name}: Rust refused ({why}); JS: {r}");
                assert_eq!(r["vars"]["surfaceWhy"].as_str(), Some(why.as_str()), "{name}");
                refused += 1;
            }
            Err(e) => {
                assert_eq!(r["err"].as_str(), Some(e.code), "{name}: {r}");
                errors += 1;
            }
        }
    }
    assert!(done >= 4 && refused >= 4 && errors >= 1, "{done} {refused} {errors}");
}
