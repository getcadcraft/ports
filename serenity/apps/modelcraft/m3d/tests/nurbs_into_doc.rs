//! JS-oracle test for `cc_m3d::nurbs_reverse::into_doc` (nurbs/reverse.js `intoDoc` of the 0.17.0 tree, run under Node): a
//! scanned mesh is fitted (the meshes are the ones of `data/nurbs_reverse_oracle.json`), the faces are added to a patch set that
//! already holds a curve, and the items (ids, names, trims, control point sums) are compared. Expected values are the Node
//! output (`data/nurbs_into_doc_oracle.json`), made with
//!   node oracle_into.mjs > tests/data/nurbs_into_doc_oracle.json
//! (imports `app/nurbs/reverse.js` and `doc.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_doc::{Geom, add, new_doc};
use cc_m3d::nurbs_json::trim_json;
use cc_m3d::nurbs_reverse::{FitOpts, Mesh, fit, into_doc};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_into_doc_oracle.json");
const REVERSE: &str = include_str!("data/nurbs_reverse_oracle.json");

fn opts_of(o: &Value) -> FitOpts {
    let mut f = FitOpts::default();
    let n = |k: &str, d: f64| o[k].as_f64().unwrap_or(d);
    let b = |k: &str, d: bool| o[k].as_bool().unwrap_or(d);
    f.tol = n("tol", f.tol);
    f.min_share = n("minShare", f.min_share);
    f.cyl_share = n("cylShare", f.cyl_share);
    f.max_patches = n("maxPatches", f.max_patches as f64) as usize;
    f.angle = n("angle", f.angle);
    f.seed = n("seed", f.seed);
    f.cylinders = b("cylinders", f.cylinders);
    f.spheres = b("spheres", f.spheres);
    f.cones = b("cones", f.cones);
    f.tori = b("tori", f.tori);
    f.var_fillets = b("varFillets", f.var_fillets);
    f.blends = b("blends", f.blends);
    f.blend_max = n("blendMax", f.blend_max);
    f.freeform = b("freeform", f.freeform);
    f.max_triangles = n("maxTriangles", f.max_triangles);
    f
}

#[test]
fn into_doc_like_the_js() {
    let o = parse(ORACLE);
    let rv = parse(REVERSE);
    let mut n = 0;
    for case in list(&o) {
        let name = case["name"].as_str().unwrap_or("");
        let rec = list(&rv["fits"]).into_iter().find(|r| r["name"].as_str() == Some(name)).unwrap_or(Value::Null);
        let pos: Vec<f64> = list(&rec["mesh"]["positions"]).iter().map(num).collect();
        let idx: Vec<usize> = list(&rec["mesh"]["indices"]).iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect();
        let result =
            fit(&Mesh { positions: &pos, indices: &idx }, &opts_of(&rec["opts"])).unwrap_or_else(|e| panic!("fit {name}: {}", e.code));
        assert_eq!(result.patches.len() as f64, num(&case["n"]));
        let seed = Curve { deg: 1, knots: vec![0.0, 0.0, 1.0, 1.0], cvs: vec![[0.0; 3], [1.0, 0.0, 0.0]], w: None };
        let (base, _) = add(&new_doc(), Geom::Curve(seed), "seed", None);
        let (doc, ids) = into_doc(&base, &result).unwrap_or_else(|e| panic!("into_doc: {}", e.code));
        let items: Vec<Value> = doc
            .items
            .iter()
            .map(|it| match &it.geom {
                Geom::Surface(s) => {
                    json!({ "id": it.id, "name": it.name, "kind": "surface", "trim": it.trim.as_ref().map(trim_json).unwrap_or(Value::Null),
                    "sum": s.cvs.iter().flatten().flat_map(|p| p.iter()).sum::<f64>(), "deg": [s.deg_u, s.deg_v] })
                }
                Geom::Curve(_) => {
                    json!({ "id": it.id, "name": it.name, "kind": "curve", "trim": Value::Null, "sum": Value::Null, "deg": Value::Null })
                }
            })
            .collect();
        same(name, &json!({ "ids": ids, "items": items }), &json!({ "ids": case["ids"], "items": case["items"] }));
        n += 1;
    }
    assert_eq!(n, 4);
}
