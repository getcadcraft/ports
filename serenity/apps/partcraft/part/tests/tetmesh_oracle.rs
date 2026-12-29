//! tetmesh.js against the JS: `tests/tetmesh_oracle.mjs` ran the 0.17.0 module under node (a box, a thin box, a rotated box, a
//! cylinder, a sphere with an exact surface record; the BVH, quality, lattice, bisection, smoothing, T10 and hostile inputs) and
//! saved what it answered (`tests/data/tetmesh_oracle.json`). Meshes are checksummed (weighted sums of the arrays) except the
//! smallest, which is compared whole. Numbers at 1e-9.

mod a2_common;
use a2_common::{dec, replay};
use cc_part::jv;
use cc_part::tetmesh as tm;
use cc_part::tetmesh_bvh as bv;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/tetmesh_oracle.json");

fn num(v: &Value) -> f64 {
    jv::as_num(Some(v)).unwrap_or(f64::NAN)
}
fn nums(v: &Value) -> Vec<f64> {
    jv::arr(Some(v)).iter().map(num).collect()
}
fn v3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn n(x: f64) -> Value {
    jv::num(x)
}
fn p3(p: [f64; 3]) -> Value {
    json!([n(p[0]), n(p[1]), n(p[2])])
}
fn usizes(v: &Value) -> Vec<usize> {
    nums(v).iter().map(|&x| x as usize).collect()
}
fn mesh_of(m: &Value) -> bv::Mesh {
    bv::Mesh {
        positions: nums(&m["positions"]),
        indices: usizes(&m["indices"]),
        tri_face: m.get("triFace").filter(|x| x.is_array()).map(|x| nums(x).iter().map(|&f| f as i32).collect()),
        edge_segs: m.get("edgeSegs").filter(|x| x.is_array()).map(nums),
    }
}
fn weighted(x: &[f64], w: usize) -> f64 {
    x.iter().enumerate().map(|(i, v)| v * ((i % w) + 1) as f64).sum()
}
fn weighted_u(x: &[usize], w: usize) -> f64 {
    x.iter().enumerate().map(|(i, v)| *v as f64 * ((i % w) + 1) as f64).sum()
}
fn opts_of(o: &Value) -> tm::Opts {
    let mut p = tm::Opts::new(jv::as_num(o.get("h")).unwrap_or(f64::NAN));
    if let Some(x) = jv::as_num(o.get("curv")) {
        p.curv = x;
    }
    if let Some(x) = jv::as_num(o.get("thick")) {
        p.thick = x;
    }
    if let Some(x) = jv::as_num(o.get("grade")) {
        p.grade = x;
    }
    if let Some(x) = jv::as_num(o.get("levels")) {
        p.levels = x;
    }
    if let Some(x) = jv::as_num(o.get("maxTets")) {
        p.max_tets = x as usize;
    }
    if let Some(x) = jv::as_num(o.get("featurePasses")) {
        p.feature_passes = x as usize;
    }
    if o.get("snap") == Some(&Value::Bool(false)) {
        p.snap = false;
    }
    p
}
fn quality_json(q: &bv::MeshQuality) -> Value {
    json!({"minDihedral": n(q.min_dihedral), "maxDihedral": n(q.max_dihedral), "maxAspect": n(q.max_aspect), "meanAspect": n(q.mean_aspect), "under5": q.under5, "hist": q.hist.to_vec()})
}
fn stats_json(s: &tm::Stats) -> Value {
    let mut o = json!({"nodes": s.nodes, "tets": s.tets, "boundaryTris": s.boundary_tris, "steiner": s.steiner, "background": s.background, "snapped": s.snapped, "projected": s.projected,
        "smoothed": s.smoothed, "volume": n(s.volume), "h": n(s.h), "exactFaces": s.exact_faces, "tessFaces": s.tess_faces, "tessTypes": s.tess_types,
        "featurePasses": s.feature_passes, "flatDropped": s.flat_dropped});
    for (k, v) in [("chamfers", s.chamfers), ("nodes10", s.nodes10), ("curvedEdges", s.curved_edges), ("straightKept", s.straight_kept)] {
        if let Some(v) = v {
            jv::set(&mut o, k, json!(v));
        }
    }
    o
}
fn summary(m: &tm::TetMesh) -> Value {
    let mut hist: HashMap<i32, usize> = HashMap::new();
    for &f in &m.bface {
        *hist.entry(f).or_default() += 1;
    }
    let mut h: Vec<(String, usize)> = hist.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    h.sort();
    json!({"nNodes": m.nodes.len() / 3, "sumNodes": n(weighted(&m.nodes, 5)), "absNodes": n(m.nodes.iter().map(|x| x.abs()).sum::<f64>()), "tets": m.tets.len() / 4,
        "sumTets": n(weighted_u(&m.tets, 7)), "btri": m.btri.len() / 3, "sumBtri": n(weighted_u(&m.btri, 7)),
        "bfaceHist": h.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "quality": quality_json(&m.quality), "stats": stats_json(&m.stats), "fieldSamples": m.field.samples, "fieldFloor": n(m.field.floor),
        "fieldSum": n(weighted(&m.field.grid, 11)), "fieldDims": m.field.dims.to_vec()})
}

#[test]
fn tetmesh_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let mut meshes: HashMap<String, Value> = HashMap::new();
    let mut faces: HashMap<String, Vec<bv::Face>> = HashMap::new();
    let mut face_json: HashMap<String, Value> = HashMap::new();
    for c in &cases {
        let name = c["input"]["name"].as_str().unwrap_or("").to_string();
        match c["fn"].as_str() {
            Some("mesh") => {
                meshes.insert(name, dec(&c["out"]["ok"]));
            }
            Some("faces") => {
                face_json.insert(name.clone(), dec(&c["out"]["ok"]));
                faces.insert(name, jv::arr(Some(&dec(&c["out"]["ok"]))).iter().map(bv::Face::from_value).collect());
            }
            _ => {}
        }
    }
    let get = |i: &Value| -> Result<(bv::Mesh, Vec<bv::Face>), String> {
        let name = i["name"].as_str().unwrap_or("");
        let m = meshes.get(name).map(mesh_of).ok_or("no such mesh")?;
        Ok((m, faces.get(name).cloned().unwrap_or_default()))
    };
    let (n_cases, bad) = replay(DATA, &|f, i| match f {
        "mesh" => Ok(meshes.get(i["name"].as_str().unwrap_or("")).cloned().unwrap_or(Value::Null)),
        "faces" => Ok(face_json.get(i["name"].as_str().unwrap_or("")).cloned().unwrap_or(Value::Null)),
        "tetMesh" | "tetMeshFull" => {
            let name = i["name"].as_str().unwrap_or("");
            let (m, fc) = if name == "empty" { (bv::Mesh::default(), Vec::new()) } else { get(i)? };
            let o = opts_of(&i["o"]);
            let r = tm::tet_mesh(&m, &fc, &o)?;
            if f == "tetMesh" {
                return Ok(summary(&r));
            }
            Ok(json!({"nodes": r.nodes.iter().map(|&x| n(x)).collect::<Vec<_>>(), "tets": r.tets, "btri": r.btri, "bface": r.bface}))
        }
        "toT10" => {
            let (m, fc) = get(i)?;
            let r = tm::tet_mesh(&m, &fc, &opts_of(&i["o"]))?;
            let b = bv::Bvh::new(&m);
            let t = tm::to_t10(&r, &m, &fc, &b);
            Ok(
                json!({"n": t.nodes.len() / 3, "sum": n(weighted(&t.nodes, 5)), "corners": t.corners, "sumTets10": n(weighted_u(&t.tets10, 9)), "sumBtri6": n(weighted_u(&t.btri6, 9)),
                "order": 2, "stats": stats_json(&t.stats)}),
            )
        }
        "bvhInfo" | "bvh" | "hit" | "triN" => {
            let (m, _) = get(i)?;
            let b = bv::Bvh::new(&m);
            match f {
                "bvhInfo" => Ok(json!({"diag": n(b.diag), "bbox": b.bbox.map(|(a, c)| json!({"min": p3(a), "max": p3(c)}))})),
                "bvh" => {
                    let p = v3(&i["p"]);
                    let even = |t: usize| t % 2 == 0;
                    let c = if i["p"] == json!([2, 2, 2]) {
                        b.closest(p, Some(&even), f64::INFINITY)
                    } else {
                        b.closest(p, None, f64::INFINITY)
                    };
                    let near: Vec<Value> = if i["p"] == json!([2, 2, 2]) {
                        Vec::new()
                    } else {
                        [1.0, 2.0, 4.0].iter().map(|&r| json!(b.near(p, r))).collect()
                    };
                    Ok(json!({"c": {"d2": n(c.d2), "tri": c.tri, "p": p3(c.p)}, "n": near, "inside": b.inside(p)}))
                }
                "hit" => Ok(match b.first_hit(v3(&i["p"]), v3(&i["d"]), 1.0, 0.0) {
                    Some((t, tri)) => json!({"t": n(t), "tri": tri}),
                    None => Value::Null,
                }),
                _ => Ok(p3(b.tri_n(num(&i["t"]) as usize))),
            }
        }
        "bvhEmpty" => {
            let b = bv::Bvh::new(&bv::Mesh::default());
            let c = b.closest([0.0; 3], None, f64::INFINITY);
            Ok(
                json!({"c": {"d2": n(c.d2), "tri": c.tri, "p": p3(c.p)}, "n": b.near([0.0; 3], 5.0), "inside": b.inside([0.0; 3]), "diag": n(b.diag), "bbox": null}),
            )
        }
        "vol" | "tq" => {
            let x = [
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.3, 0.3, 0.3, 1.0, 1.0, 0.02, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.4, 0.4, 0.0,
            ];
            let v = usizes(&i["v"]);
            if f == "vol" {
                return Ok(n(bv::tet_volume(&x, v[0], v[1], v[2], v[3])));
            }
            let q = bv::tet_quality(&x, [v[0], v[1], v[2], v[3]]);
            Ok(json!({"minDih": n(q.min_dih), "maxDih": n(q.max_dih), "aspect": n(q.aspect)}))
        }
        "mq" => {
            let x = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.3, 0.3, 0.3];
            let t: Vec<usize> = if cases_is_empty_mq(i) { vec![] } else { vec![0, 1, 2, 3, 0, 1, 2, 4, 4, 1, 2, 3] };
            Ok(quality_json(&bv::mesh_quality(if t.is_empty() { &[] } else { &x }, &t)))
        }
        "bcc" => {
            let l = tm::bcc_lattice(v3(&i["bmin"]), v3(&i["bmax"]), num(&i["h"]))?;
            Ok(
                json!({"n": l.pts.n, "sumP": n(weighted(&l.pts.a, 5)), "tets": l.tets.len() / 4, "sumT": n(weighted_u(&l.tets, 7)), "spacing": p3(l.spacing), "cubes": l.cubes.to_vec()}),
            )
        }
        "bisect" => bisect_case(),
        "improve" => {
            let mut nodes = vec![
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.3, 0.3, 0.001, 1.0, 1.0, 1.0, -1.0, 0.2, 0.3, 0.2, -1.0, 0.3,
            ];
            let tets = [0, 1, 2, 4, 0, 1, 3, 4, 1, 2, 3, 4, 0, 2, 3, 4];
            let mv = tm::improve_interior(&mut nodes, &tets, &[0, 1, 2, 0, 1, 3, 1, 2, 3, 0, 2, 3], 10.0);
            Ok(json!({"mv": mv, "nodes": nodes.iter().map(|&x| n(x)).collect::<Vec<_>>()}))
        }
        "detJ" => {
            let mut el = vec![
                0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.5,
                0.5, 0.0, 0.5, 0.0, 0.5, 0.5,
            ];
            if DET_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
                el[14] += 0.4;
            }
            Ok(Value::Array(tm::t10_det_j(&el, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]).into_iter().map(n).collect()))
        }
        "faceCounts" => {
            let fs = fixture_faces();
            let (e, t, ty) = tm::face_counts(&[0, 0, 1, 2, 3, 4, 4, 6, -1, 9, 3], &fs);
            Ok(json!({"exactFaces": e, "tessFaces": t, "tessTypes": ty}))
        }
        "exact" => {
            let fs = fixture_faces();
            let idx = EXACT_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(json!(bv::exact_face(fs.get(idx))))
        }
        other => Err(format!("unknown {other}")),
    });
    assert!(bad.is_empty(), "{} cases, {} wrong:\n{}", n_cases, bad.len(), bad.join("\n"));
    assert!(n_cases > 150);
}

static DET_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static EXACT_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MQ_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn cases_is_empty_mq(_i: &Value) -> bool {
    MQ_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1
}

fn fixture_faces() -> Vec<bv::Face> {
    let fs = json!([{"type": "plane", "n": [0, 0, 1], "o": [0, 0, 0]}, {"type": "plane"}, {"type": "cylinder", "axis": {"o": [0, 0, 0], "d": [0, 0, 1]}, "r": 2},
        {"type": "cylinder", "axis": {"o": [0, 0, 0], "d": [0, 0, 1]}, "r": 0}, {"type": "bspline"}, {"surf": {"type": "sphere", "c": [0, 0, 0], "r": 1, "range": [0, 1, 0, 1]}}, {}]);
    jv::arr(Some(&fs)).iter().map(bv::Face::from_value).collect()
}

static BIS_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn bisect_case() -> Result<Value, String> {
    let first = BIS_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
    let l = tm::bcc_lattice([0.0; 3], [4.0; 3], 2.0)?;
    let mut pts = l.pts;
    let t2 = if first {
        tm::bisect_refine(&mut pts, l.tets, &mut |e, tt, _| tt[4 * e] % 3 == 0, 2, usize::MAX)?
    } else {
        tm::bisect_refine(&mut pts, l.tets, &mut |e, _, _| e < 10, 3, 600)?
    };
    if first {
        Ok(json!({"n": pts.n, "tets": t2.len() / 4, "sumT": n(weighted_u(&t2, 7)), "sumP": n(weighted(&pts.a, 5))}))
    } else {
        Ok(json!({"n": pts.n, "tets": t2.len() / 4, "sumT": n(weighted_u(&t2, 7))}))
    }
}
