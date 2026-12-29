//! boxlid-mesh.js (0.17.0) against the JS: `tests/boxlid_mesh_oracle.mjs` ran `rrect`, `ringSolid` (on the real manifold-3d
//! 3.5.4 wasm) and `faceRing` (on hand-built rim faces, good and hostile) under node:
//! `node tests/boxlid_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/boxlid_mesh_oracle.json`.

mod common;

use cc_part::boxlid_mesh as b;
use cc_part::meshfaces::FaceRec;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/boxlid_mesh_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn f1(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn fv(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f1).collect()).unwrap_or_default()
}
fn p3(v: &Value) -> [f64; 3] {
    let a = fv(v);
    [a.first().copied().unwrap_or(f64::NAN), a.get(1).copied().unwrap_or(f64::NAN), a.get(2).copied().unwrap_or(f64::NAN)]
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|p| [f1(&p[0]), f1(&p[1])]).collect()).unwrap_or_default()
}
fn j2(l: &[[f64; 2]]) -> Value {
    Value::Array(l.iter().map(|p| json!([nj(p[0]), nj(p[1])])).collect())
}
/// manifold-3d's JS binding words a status ("Non-finite vertex"); the table has the ones the cases reach.
fn status_words(s: &str) -> String {
    match s {
        "NonFiniteVertex" => "Non-finite vertex".into(),
        "NotManifold" => "Not manifold".into(),
        other => other.to_string(),
    }
}

#[test]
fn boxlid_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match op {
            "rrect" => Ok(j2(&b::rrect(f1(&a["L"]), f1(&a["W"]), f1(&a["r"]), f1(&a["n"]), f1(&a["cx"]), f1(&a["cy"])))),
            "ringSolid" => b::ring_solid(f1(&a["L"]), f1(&a["W"]), f1(&a["r"]), f1(&a["n"]), &pts(&a["prof"])).map_err(|e| status_words(&e)).map(|m| {
                let g = m.get_mesh();
                let np = g.num_prop as usize;
                let (p, ix) = (&g.vert_properties, &g.tri_verts);
                let mut lo = [f64::INFINITY; 3];
                let mut hi = [f64::NEG_INFINITY; 3];
                let mut i = 0;
                while i + 2 < p.len() {
                    for k in 0..3 {
                        lo[k] = lo[k].min(f64::from(p[i + k]));
                        hi[k] = hi[k].max(f64::from(p[i + k]));
                    }
                    i += np;
                }
                let mut area = 0.0;
                for t in (0..ix.len()).step_by(3) {
                    let (aa, bb, cc) = (ix[t] as usize * np, ix[t + 1] as usize * np, ix[t + 2] as usize * np);
                    let q = |o: usize, k: usize| f64::from(p[o + k]);
                    let u = [q(bb, 0) - q(aa, 0), q(bb, 1) - q(aa, 1), q(bb, 2) - q(aa, 2)];
                    let v = [q(cc, 0) - q(aa, 0), q(cc, 1) - q(aa, 1), q(cc, 2) - q(aa, 2)];
                    area += ((u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]).hypot(u[0] * v[1] - u[1] * v[0])) / 2.0;
                }
                json!({"volume": nj(m.volume()), "numTri": m.num_tri(), "numVert": p.len() / np, "lo": lo.map(nj), "hi": hi.map(nj), "area": nj(area)})
            }),
            "faceRing" => {
                let bb = &a["B"];
                let positions = fv(&bb["mesh"]["positions"]);
                let indices: Vec<u32> = fv(&bb["mesh"]["indices"]).iter().map(|&x| x as u32).collect();
                let tri_face: Vec<i32> = fv(&bb["triFace"]).iter().map(|&x| x as i32).collect();
                let faces: Vec<FaceRec> = bb["faces"]
                    .as_array()
                    .map(|fs| {
                        fs.iter()
                            .map(|f| FaceRec {
                                name: f["name"].as_str().map(str::to_string),
                                ty: f["type"].as_str().unwrap_or("").to_string(),
                                area: f1(&f["area"]),
                                at: p3(&f["at"]),
                                n: f.get("n").filter(|x| !x.is_null()).map(p3),
                                o: f.get("o").filter(|x| !x.is_null()).map(p3),
                                axis: None,
                                r: None,
                                surf: None,
                                was: None,
                                split: false,
                                line: None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let fi = a["fi"].as_u64().unwrap_or(0) as usize;
                match faces.get(fi).and_then(|fc| b::face_ring_of(&positions, &indices, &tri_face, &faces, fc)) {
                    Some(r) => Ok(json!({"loops": r.loops.iter().map(|l| j2(l)).collect::<Vec<_>>(), "n": r.n.map(nj), "X": r.x.map(nj), "Y": r.y.map(nj), "o": r.o.map(nj)})),
                    None => Err("no ring".to_string()),
                }
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(i, op, &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 70, "{} cases", cases.len());
}
