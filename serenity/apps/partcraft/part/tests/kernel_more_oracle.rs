//! kernel.js (0.17.0) `thickPatch`, `sweptAlong` and `importFaceBody` against the JS: `tests/kernel_more_oracle.mjs` cut them out of
//! the file and ran them on the real manifold-3d 3.5.4 wasm under node:
//! `node tests/kernel_more_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/kernel_more_oracle.json`.
//! The solids are built here with cc-manifold, the same constructors the JS calls.

mod common;

use cc_manifold::Manifold;
use cc_part::kernel_more as k;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/kernel_more_oracle.json");
type V3 = [f64; 3];

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn f1(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn fv(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f1).collect()).unwrap_or_default()
}
fn summary(m: &Manifold) -> Value {
    let g = m.get_mesh();
    let np = g.num_prop as usize;
    let (p, ix) = (&g.vert_properties, &g.tri_verts);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut i = 0;
    while i + 2 < p.len() {
        for c in 0..3 {
            lo[c] = lo[c].min(f64::from(p[i + c]));
            hi[c] = hi[c].max(f64::from(p[i + c]));
        }
        i += np;
    }
    let mut area = 0.0;
    for t in (0..ix.len()).step_by(3) {
        let (a, b, c) = (ix[t] as usize * np, ix[t + 1] as usize * np, ix[t + 2] as usize * np);
        let q = |o: usize, c: usize| f64::from(p[o + c]);
        let u = [q(b, 0) - q(a, 0), q(b, 1) - q(a, 1), q(b, 2) - q(a, 2)];
        let v = [q(c, 0) - q(a, 0), q(c, 1) - q(a, 1), q(c, 2) - q(a, 2)];
        area += ((u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]).hypot(u[0] * v[1] - u[1] * v[0])) / 2.0;
    }
    json!({"volume": nj(m.volume()), "numTri": m.num_tri(), "lo": lo.map(nj), "hi": hi.map(nj), "area": nj(area)})
}
fn solid(name: &str) -> Manifold {
    match name {
        "cube" => Manifold::cube([4.0, 3.0, 2.0], false),
        "sphere" => Manifold::sphere(3.0, 12),
        "cyl" => Manifold::cylinder(3.0, 2.0, 2.0, 16, false),
        "L" => Manifold::union(&[Manifold::cube([6.0, 2.0, 2.0], false), Manifold::cube([2.0, 2.0, 6.0], false)]),
        "moved" => Manifold::cube([3.0, 3.0, 3.0], false).translate([1.0, 2.0, 3.0]),
        _ => Manifold::cylinder(4.0, 3.0, 0.5, 12, false),
    }
}

#[test]
fn kernel_more_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let sph = Manifold::sphere(3.0, 12).get_mesh();
    let sp: Vec<V3> = (0..sph.vert_properties.len() / 3).map(|i| [f64::from(sph.vert_properties[i * 3]), f64::from(sph.vert_properties[i * 3 + 1]), f64::from(sph.vert_properties[i * 3 + 2])]).collect();
    let tri_list: Vec<[u32; 3]> = sph.tri_verts.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "thickPatch" => {
                let tris: Vec<[u32; 3]> = match a["pn"].as_str().unwrap_or("") {
                    "upper" => tri_list.iter().copied().filter(|t| t.iter().all(|&v| sp[v as usize][2] > 0.5)).collect(),
                    "all" => tri_list.clone(),
                    "one" => vec![tri_list[0]],
                    "two" => tri_list[..2].to_vec(),
                    "empty" => vec![],
                    _ => vec![[0, 1, 2], [0, 2, 3]],
                };
                let o = a["o"].as_str().unwrap_or("");
                let inn = a["inn"].as_str().unwrap_or("");
                let outer = |i: u32| {
                    let p = sp[i as usize];
                    if o == "lift" { [p[0], p[1], p[2] + 2.0] } else { [p[0] * 1.2, p[1] * 1.2, p[2] * 1.2] }
                };
                let inner = |i: u32| {
                    let p = sp[i as usize];
                    match inn {
                        "back" => [p[0], p[1], p[2] - 0.0003],
                        "radial" => [p[0] * 0.8, p[1] * 0.8, p[2] * 0.8],
                        _ => p,
                    }
                };
                Ok(k::thick_patch(&tris, &outer, &inner).map_or(Value::Null, |m| summary(&m)))
            }
            "sweptAlong" => {
                let n = fv(&a["n"]);
                Ok(summary(&k::swept_along(&solid(a["sn"].as_str().unwrap_or("")), [n[0], n[1], n[2]], f1(&a["len"]))))
            }
            "importFaceBody" => {
                let m = &a["mesh"];
                let tf: Option<Vec<i32>> = m.get("triFace").filter(|x| !x.is_null()).map(|x| fv(x).iter().map(|&v| v as i32).collect());
                let solids: Vec<k::BoxSolid> = a["solids"]
                    .as_array()
                    .map(|s| {
                        s.iter()
                            .map(|x| k::BoxSolid {
                                id: x["id"].clone(),
                                bbox: x.get("box").filter(|b| !b.is_null()).map(|b| {
                                    let v = fv(b);
                                    [v[0], v[1], v[2], v[3], v[4], v[5]]
                                }),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let idx: Vec<u32> = fv(&m["indices"]).iter().map(|&v| v as u32).collect();
                Ok(k::import_face_body(&fv(&m["positions"]), &idx, tf.as_deref(), f1(&a["nFaces"]), &solids).map_or(Value::Null, Value::Array))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 120, "{} cases", cases.len());
}
