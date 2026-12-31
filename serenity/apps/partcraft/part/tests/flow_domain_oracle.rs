//! flow-domain.js (0.17.0) against the JS: `tests/oracle_js/flow_domain_oracle.mjs` ran flowDomain (internal with lids from flat faces and from the
//! spec's planes, with caps, with errors; external in several directions), faceNormal, faceHoleArea, lidCells and frontalArea on a box, a square tube
//! and a thin tube, saving the summaries (cell counts and checksums, groups, the cut links):
//! `node tests/oracle_js/flow_domain_oracle.mjs <partcraft-0.17.0>/app > tests/data/flow_domain_oracle.json`.

mod common;

use cc_part::flow::Q;
use cc_part::flow_domain as fd;
use cc_part::jv;
use cc_part::thermal::Grid;
use cc_part::voxel::{BBox, TriMesh, mesh_bbox, voxelize};
use common::close;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const DATA: &str = include_str!("data/flow_domain_oracle.json");

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    [f(a.first().unwrap_or(&Value::Null)), f(a.get(1).unwrap_or(&Value::Null)), f(a.get(2).unwrap_or(&Value::Null))]
}
fn mesh_of(v: &Value) -> TriMesh {
    TriMesh {
        positions: jv::arr(v.get("positions")).iter().map(f).collect(),
        indices: jv::arr(v.get("indices")).iter().map(|x| x.as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(usize::MAX)).collect(),
        tri_face: v.get("triFace").filter(|t| t.is_array()).map(|t| jv::arr(Some(t)).iter().map(f).collect()),
    }
}
fn spec_of(v: &Value) -> fd::Spec {
    let b = &v["box"];
    fd::Spec {
        external: v["type"] == "external",
        h: f(&v["h"]),
        openings: jv::arr(v.get("openings"))
            .iter()
            .map(|o| fd::Opening {
                role: o["role"].as_str().unwrap_or("").to_string(),
                faces: jv::arr(o.get("faces")).iter().map(f).collect(),
            })
            .collect(),
        box_: (f(&b["up"]), f(&b["down"]), f(&b["side"])),
        dir: if v.get("dir").is_some() { v3(&v["dir"]) } else { [0.0; 3] },
        interpolated: v.get("interpolated") != Some(&Value::Bool(false)),
        faces: jv::arr(v.get("faces"))
            .iter()
            .map(|x| {
                x.as_object().map(|_| fd::FaceSpec {
                    kind: x.get("type").and_then(Value::as_str).unwrap_or("").to_string(),
                    n: x.get("n").map(v3),
                    o: x.get("o").map(v3),
                    area: x.get("area").and_then(Value::as_f64),
                })
            })
            .collect(),
    }
}
fn summary(d: &fd::Domain) -> Value {
    let n = d.nx * d.ny * d.nz;
    let mut hist: BTreeMap<i32, usize> = BTreeMap::new();
    let mut ksum = 0.0;
    let mut first: Vec<Value> = Vec::new();
    for e in 0..n {
        let k = d.kind[e];
        *hist.entry(k).or_default() += 1;
        ksum += (e as f64 + 1.0) * (f64::from(k) + 3.0);
        if k != 0 && k != -1 && first.len() < 80 {
            first.push(json!([e, k]));
        }
    }
    let (mut wn, mut sg, mut sq, mut sd, mut sn, mut nulln) = (0usize, 0.0, 0.0, 0.0, 0.0, 0usize);
    let mut wfirst: Vec<Value> = Vec::new();
    for e in 0..n {
        for q in 1..Q {
            let Some(l) = d.wall_group(e, q) else { continue };
            wn += 1;
            sg += l.g as f64;
            sq += l.q;
            sd += l.d;
            match l.n {
                Some(nn) => sn += nn[0] + 2.0 * nn[1] + 3.0 * nn[2],
                None => nulln += 1,
            }
            if wfirst.len() < 25 {
                wfirst.push(json!([e, q, {"g": l.g, "q": jv::num(l.q), "d": jv::num(l.d), "n": l.n.map(jv::pt3)}]));
            }
        }
    }
    let hist_json: serde_json::Map<String, Value> = hist.iter().map(|(k, c)| (k.to_string(), json!(c))).collect();
    json!({
        "nx": d.nx, "ny": d.ny, "nz": d.nz, "h": jv::num(d.h), "origin": jv::pt3(d.origin), "hist": hist_json, "ksum": jv::num(ksum), "first": first,
        "solid": d.solid.iter().filter(|s| **s != 0).count(),
        "groups": d.groups.iter().map(|g| g.as_ref().map_or(Value::Null, fd::Group::to_json)).collect::<Vec<_>>(),
        "openingGroups": d.opening_groups, "faceMode": d.face_mode, "counts": d.counts.to_json(), "problems": d.problems, "wallLinks": d.wall_links(),
        "wall": {"n": wn, "sumG": jv::num(sg), "sumQ": jv::num(sq), "sumD": jv::num(sd), "sumN": jv::num(sn), "nullN": nulln, "first": wfirst},
    })
}

#[test]
fn flow_domain_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let meshes: BTreeMap<String, TriMesh> =
        root["meshes"].as_object().expect("meshes").iter().map(|(k, v)| (k.clone(), mesh_of(v))).collect();
    let nofaces = TriMesh { positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], indices: vec![0, 1, 2], tri_face: None };
    let cases = jv::arr(root.get("cases"));
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let a = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let mesh_named = |n: &str| if n == "nofaces" { Some(&nofaces) } else { meshes.get(n) };
        let name = a(0).as_str().unwrap_or("").to_string();
        let got: Result<Value, String> = match op {
            "flowDomain" => {
                let m = mesh_named(&name).expect("mesh");
                fd::flow_domain(m, &spec_of(&a(1))).map(|d| summary(&d))
            }
            "faceNormal" => fd::face_normal(mesh_named(&name).expect("mesh"), f(&a(1))).map(|r| r.to_json()),
            "faceHoleArea" => fd::face_hole_area(mesh_named(&name).expect("mesh"), f(&a(1)), v3(&a(2)))
                .map(|(h, l)| json!({"holes": jv::num(h), "loops": l})),
            "lidCells" => {
                let m = mesh_named(&name).expect("mesh");
                let h = f(&a(1));
                let bb = mesh_bbox(m);
                let bx = BBox { min: bb.min.map(|v| v - 2.0 * h), max: bb.max.map(|v| v + 2.0 * h) };
                let vox = voxelize(m, h, Some(&bx), false).expect("voxelize");
                let g: &Grid = &vox.grid;
                fd::lid_cells(g, &g.solid, m, f(&a(2)), v3(&a(3)), v3(&a(4))).map(|r| match r {
                    None => Value::Null,
                    Some(l) => json!({"n": l.cells.len(), "sum": l.cells.iter().sum::<usize>(), "first": l.cells.iter().take(20).collect::<Vec<_>>(),
                                       "holes": l.holes, "area": jv::num(l.area)}),
                })
            }
            "frontalArea" => fd::frontal_area(mesh_named(&name).expect("mesh"), v3(&a(1)), a(2).as_f64().unwrap_or(1024.0)).map(jv::num),
            other => {
                bad.push(format!("case {i}: unknown op {other}"));
                continue;
            }
        };
        match (got, c["out"].get("ok"), c["out"].get("err")) {
            (Ok(g), Some(want), _) => close(&g, want, &format!("case {i} {op} {:?}", c["args"].get(1)), &mut bad),
            (Err(e), _, Some(want)) if Value::String(e.clone()) == *want => {}
            (g, w, e) => bad.push(format!("case {i} {op}: got {g:?}, JS ok={w:?} err={e:?}")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
}
