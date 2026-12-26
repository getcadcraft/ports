//! Oracle from node with app/mesh/pieces.js, app/mesh/mask.js, app/mesh/modifiers.js and app/mesh.js at modelcraft-0.16.0:
//!   node pieces_oracle.mjs > tests/data/pieces_mask_oracle.json  (the meshes are built from the specs stored in the JSON:
//!   cubes, loose points, dead faces, paints, uv / colour / face / normal layers, sharp edges; joins with identity,
//!   translation, mirror, rotation, scale, shear and a singular matrix; masks closed, open, two parts, nested).
use cc_m3d::mesh_mask::{inside, mask_solid, mask_weights};
use cc_m3d::mesh_pieces::{JoinPart, join_meshes, piece_faces, split_mesh, take_faces};
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh, MeshArrays};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/pieces_mask_oracle.json")).expect("oracle json")
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn near(a: f64, b: f64, rel: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= rel * (1.0 + b.abs())
}
fn sum_check(what: &str, a: &[f64], want: &Value) {
    assert_eq!(a.len() as f64, f(&want["n"]), "{what} length");
    let (mut s, mut w) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        s += x;
        w += x * ((i % 13) + 1) as f64;
    }
    assert!(near(s, f(&want["s"]), 1e-8), "{what} sum {s} vs {}", want["s"]);
    assert!(near(w, f(&want["w"]), 1e-8), "{what} weighted {w} vs {}", want["w"]);
    for (k, x) in want["f"].as_array().unwrap().iter().enumerate() {
        assert!(near(a[k], f(x), 1e-9), "{what} first[{k}]");
    }
    let last = want["l"].as_array().unwrap();
    for (k, x) in last.iter().enumerate() {
        assert!(near(a[a.len() - last.len() + k], f(x), 1e-9), "{what} last[{k}]");
    }
}
fn i2f<T: Copy + Into<f64>>(v: &[T]) -> Vec<f64> {
    v.iter().map(|x| (*x).into()).collect()
}
fn arrays_check(what: &str, a: &MeshArrays, want: &Value) {
    assert_eq!(a.nv as f64, f(&want["nv"]), "{what} nv");
    assert_eq!(a.nf as f64, f(&want["nf"]), "{what} nf");
    sum_check(&format!("{what} p"), &a.p, &want["p"]);
    sum_check(&format!("{what} fc"), &i2f(&a.fc), &want["fc"]);
    sum_check(&format!("{what} fi"), &i2f(&a.fi), &want["fi"]);
    sum_check(&format!("{what} fm"), &i2f(&a.fm), &want["fm"]);
    sum_check(&format!("{what} ff"), &i2f(&a.ff), &want["ff"]);
    sum_check(&format!("{what} vf"), &i2f(&a.vf), &want["vf"]);
    sum_check(&format!("{what} hf"), &i2f(&a.hf), &want["hf"]);
    let paints: Vec<&str> = want["paints"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert_eq!(a.paints.iter().map(String::as_str).collect::<Vec<_>>(), paints, "{what} paints");
    let wa = want["attrs"].as_array().unwrap();
    assert_eq!(a.attrs.len(), wa.len(), "{what} layer count");
    for (l, w) in a.attrs.iter().zip(wa) {
        assert_eq!(l.name, w["name"].as_str().unwrap(), "{what} layer name");
        assert_eq!(l.size as f64, f(&w["size"]));
        let dom = match l.domain {
            Domain::Vertex => "vertex",
            Domain::Corner => "corner",
            Domain::Face => "face",
            Domain::Edge => "edge",
        };
        assert_eq!(dom, w["domain"].as_str().unwrap(), "{what} layer domain");
        sum_check(&format!("{what} layer {}", l.name), &l.data, &w["data"]);
    }
}

fn build(s: &Value) -> Mesh {
    let pts: Vec<[f64; 3]> = s["pts"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect();
    let faces: Vec<Vec<i32>> =
        s["faces"].as_array().unwrap().iter().map(|fc| fc.as_array().unwrap().iter().map(|x| f(x) as i32).collect()).collect();
    let mut m = Mesh::from_lists(&pts, &faces).unwrap();
    for (fi, p) in s["paint"].as_array().unwrap().iter().enumerate() {
        if let Some(p) = p.as_str().filter(|p| !p.is_empty()) {
            if fi < faces.len() {
                let i = m.paint_index(p).unwrap();
                m.set_face_mat(fi as i32, i);
            }
        }
    }
    if s["uv"].as_bool().unwrap() {
        m.add_attr("uv", Domain::Corner, 2, AttrType::F32, 0.0).unwrap();
        for h in 0..m.nh {
            m.set_attr("uv", h as i32, &[(h % 7) as f64 / 7.0, (h % 5) as f64 / 5.0]).unwrap();
        }
    }
    if s["color"].as_bool().unwrap() {
        m.add_attr("color", Domain::Vertex, 4, AttrType::F32, 1.0).unwrap();
        for v in 0..m.nv {
            m.set_attr("color", v as i32, &[v as f64 / 10.0, 0.5, 1.0 - v as f64 / 20.0, 1.0]).unwrap();
        }
    }
    if s["fattr"].as_bool().unwrap() {
        m.add_attr("w", Domain::Face, 1, AttrType::F32, 0.0).unwrap();
        for fa in 0..m.nf {
            m.set_attr("w", fa as i32, &[fa as f64 * 0.5]).unwrap();
        }
    }
    if s["normal"].as_bool().unwrap() {
        m.add_attr("normal", Domain::Corner, 3, AttrType::F32, 0.0).unwrap();
        for h in 0..m.nh {
            let (x, y, z) = (1.0 + (h % 3) as f64, 0.5 * (h % 4) as f64, -((h % 2) as f64));
            let l = (x * x + y * y + z * z).sqrt();
            m.set_attr("normal", h as i32, &[x / l, y / l, z / l]).unwrap();
        }
    }
    for sh in s["sharp"].as_array().unwrap() {
        let (fa, k) = (f(&sh[0]) as i32, f(&sh[1]) as usize);
        let cs = m.face_corners(fa);
        if let Some(&h) = cs.get(k) {
            m.set_edge_flag(h, 8, true);
        }
    }
    let dead: Vec<i32> = s["dead"].as_array().unwrap().iter().map(|x| f(x) as i32).collect();
    if !dead.is_empty() {
        m.remove_faces(&dead, false);
    }
    m
}

#[test]
fn pieces_match_js() {
    let d = data();
    for (name, row) in d["pieces"].as_object().unwrap() {
        let m = build(&d["specs"][name]);
        arrays_check(&format!("{name} before"), &m.to_arrays(), &row["before"]);
        let pf = piece_faces(&m);
        let want: Vec<Vec<i32>> =
            row["pieceFaces"].as_array().unwrap().iter().map(|g| g.as_array().unwrap().iter().map(|x| f(x) as i32).collect()).collect();
        assert_eq!(pf, want, "{name} pieceFaces");
        for (key, max) in [("splitInfinity", None), ("split1", Some(1)), ("split2", Some(2))] {
            let key = if key == "splitInfinity" { "splitnull" } else { key };
            let w = row.get(key).or_else(|| row.get("splitInfinity")).unwrap();
            let r = split_mesh(&m, max).unwrap();
            assert_eq!(r.count as f64, f(&w["count"]), "{name} {key} count");
            match (&r.meshes, &w["meshes"]) {
                (Some(ms), wm) if !wm.is_null() => {
                    assert_eq!(ms.len(), wm.as_array().unwrap().len());
                    for (i, (mm, ww)) in ms.iter().zip(wm.as_array().unwrap()).enumerate() {
                        arrays_check(&format!("{name} {key} piece {i}"), &mm.to_arrays(), ww);
                    }
                }
                (None, wm) => assert!(wm.is_null(), "{name} {key} should have meshes"),
                _ => panic!("{name} {key} meshes presence"),
            }
        }
        for t in row["take"].as_array().unwrap() {
            let fs: Vec<i32> = t["fs"].as_array().unwrap().iter().map(|x| f(x) as i32).collect();
            arrays_check(&format!("{name} take {fs:?}"), &take_faces(&m, &fs).unwrap().to_arrays(), &t["out"]);
        }
    }
}

#[test]
fn join_matches_js() {
    let d = data();
    for (ci, c) in d["join"].as_array().unwrap().iter().enumerate() {
        let meshes: Vec<Mesh> = c["parts"].as_array().unwrap().iter().map(|p| build(&d["specs"][p[0].as_str().unwrap()])).collect();
        let parts: Vec<JoinPart> = c["parts"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&meshes)
            .map(|(p, m)| {
                let mut mm = [0.0; 16];
                for (k, x) in p[1].as_array().unwrap().iter().enumerate() {
                    mm[k] = f(x);
                }
                JoinPart { mesh: m, m: mm, paint: p[2].as_str().map(String::from) }
            })
            .collect();
        let r = join_meshes(&parts).unwrap();
        arrays_check(&format!("join {ci}"), &r.to_arrays(), &c["out"]);
    }
}

#[test]
fn mask_matches_js() {
    let d = data();
    let pts: Vec<[f64; 3]> = d["maskPoints"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1]), f(&p[2])]).collect();
    let wm = Mesh::from_lists(&pts, &[vec![0, 1, 2]]).unwrap();
    let cube = |o: [f64; 3], s: f64| -> (Vec<[f64; 3]>, Vec<Vec<i32>>) {
        (
            [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]]
                .iter()
                .map(|p| [o[0] + p[0] * s, o[1] + p[1] * s, o[2] + p[2] * s])
                .collect(),
            vec![vec![0, 3, 2, 1], vec![4, 5, 6, 7], vec![0, 1, 5, 4], vec![1, 2, 6, 5], vec![2, 3, 7, 6], vec![3, 0, 4, 7]],
        )
    };
    let join = |a: (Vec<[f64; 3]>, Vec<Vec<i32>>), b: (Vec<[f64; 3]>, Vec<Vec<i32>>)| {
        let base = a.0.len() as i32;
        let mut pts = a.0;
        pts.extend(b.0);
        let mut faces = a.1;
        faces.extend(b.1.into_iter().map(|f| f.into_iter().map(|v| v + base).collect()));
        (pts, faces)
    };
    for row in d["mask"].as_array().unwrap() {
        let name = row["name"].as_str().unwrap();
        let (p, faces) = match name {
            "cube" => cube([0.0; 3], 1.0),
            "open" => {
                let (p, f) = cube([0.0; 3], 1.0);
                (p, f[..5].to_vec())
            }
            "two" => join(cube([0.0; 3], 1.0), cube([3.0, 0.0, 0.0], 2.0)),
            _ => join(cube([0.0; 3], 4.0), cube([1.0, 1.0, 1.0], 1.0)),
        };
        let pos: Vec<f64> = p.iter().flatten().copied().collect();
        let mut tri: Vec<u32> = vec![];
        for fc in &faces {
            for i in 1..fc.len() - 1 {
                tri.extend([fc[0] as u32, fc[i] as u32, fc[i + 1] as u32]);
            }
        }
        let parts: Option<Vec<usize>> = row["parts"].as_array().map(|a| a.iter().map(|x| f(x) as usize).collect());
        let mut solid = mask_solid(&pos, &tri, parts.as_deref());
        assert_eq!(solid.parts.len() as f64, f(&row["nparts"]), "{name} parts");
        assert_eq!(solid.open as f64, f(&row["open"]), "{name} open");
        for (sp, w) in solid.parts.iter().zip(row["inside"].as_array().unwrap()) {
            for (i, q) in pts.iter().enumerate() {
                assert_eq!(inside(sp, *q), f(&w[i]) == 1.0, "{name} inside {q:?}");
            }
        }
        for (key, w) in row["weights"].as_object().unwrap() {
            let bits: Vec<&str> = key.split('|').collect();
            let got = mask_weights(&mut solid, &wm, bits[0], bits[1].parse().unwrap(), bits[2] == "true");
            let want = w.as_array().unwrap();
            assert_eq!(got.len(), want.len());
            for (i, (g, x)) in got.iter().zip(want).enumerate() {
                assert!(near(*g, f(x), 1e-9), "{name} weights {key} [{i}]: {g} vs {x}");
            }
        }
    }
    let pos = [0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 0., 0., 0., 1., 0., 0.];
    let tri: Vec<u32> = vec![0, 1, 2, 0, 2, 3, 0, 3, 1, 1, 3, 2, 0, 4, 5, 4, 5, 6];
    let s = mask_solid(&pos, &tri, None);
    assert_eq!((s.parts.len() as f64, s.open as f64), (f(&d["maskDegenerate"]["nparts"]), f(&d["maskDegenerate"]["open"])));
}
