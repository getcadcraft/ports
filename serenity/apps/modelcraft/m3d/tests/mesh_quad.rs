//! Oracle from node with app/mesh/quad-field.js and app/mesh/quad-remesh.js at modelcraft-0.16.0 (copies with the modules'
//! internals exported, their logic unchanged; the meshes, options and seeds are in the data file):
//!   node quad_oracle.mjs > tests/data/quad_oracle.json
//! Covers the generator and shuffle, turnMatch, solve3, tangent, weld, splitLong, prepare, the levels, curvature, the cross
//! field, the position field, readGrid, buildFaces, cutPolygon, joinOdd, closeHoles, joinTriangles, quadScore, segmentIndex,
//! sourceSegments, holdsTogether, weldCoincident, cleanQuadOpts and the whole quadRemesh on six shapes.
use cc_m3d::mesh_quad::{
    QuadError, build_faces, clean_quad_opts, close_holes, cut_polygon, holds_together, join_odd, join_triangles, position_field,
    quad_remesh, quad_score, read_grid, segment_index, source_segments, weld_coincident,
};
use cc_m3d::mesh_quad_field::{
    FieldOpts, Seg, build_levels, cross_field, curvature, graph_of, prepare, rng, shuffled, solve3, split_long, tangent, turn_match, weld,
};
use cc_m3d::mesh_ws::{FL_SHARP, Mesh};
use serde_json::Value;
use std::collections::HashSet;

fn data() -> Value {
    serde_json::from_str(include_str!("data/quad_oracle.json")).expect("oracle json")
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn near(a: f64, b: f64, rel: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= rel * (1.0 + b.abs())
}
fn chk(what: &str, a: &[f64], want: &Value, rel: f64) {
    assert_eq!(a.len() as f64, f(&want["n"]), "{what} length");
    let (mut s, mut w) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        s += x;
        w += x * ((i % 13) + 1) as f64;
    }
    assert!(near(s, f(&want["s"]), rel * 10.0), "{what} sum {s} vs {}", want["s"]);
    assert!(near(w, f(&want["w"]), rel * 10.0), "{what} weighted {w} vs {}", want["w"]);
    for (k, x) in want["f"].as_array().unwrap().iter().enumerate() {
        assert!(near(a[k], f(x), rel), "{what} first[{k}]");
    }
    let last = want["l"].as_array().unwrap();
    for (k, x) in last.iter().enumerate() {
        assert!(near(a[a.len() - last.len() + k], f(x), rel), "{what} last[{k}]");
    }
}
fn us(v: &[usize]) -> Vec<f64> {
    v.iter().map(|&x| x as f64).collect()
}
fn u8s(v: &[u8]) -> Vec<f64> {
    v.iter().map(|&x| f64::from(x)).collect()
}
fn i32s(v: &[i32]) -> Vec<f64> {
    v.iter().map(|&x| f64::from(x)).collect()
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn shape(d: &Value, name: &str) -> Mesh {
    let g = &d["shapes"][name];
    let pts: Vec<[f64; 3]> = g["pts"].as_array().unwrap().iter().map(p3).collect();
    let faces: Vec<Vec<i32>> =
        g["faces"].as_array().unwrap().iter().map(|fc| fc.as_array().unwrap().iter().map(|x| f(x) as i32).collect()).collect();
    let mut m = Mesh::from_lists(&pts, &faces).unwrap();
    if name == "box" {
        for pr in d["sharpPairs"].as_array().unwrap() {
            let (a, b) = (f(&pr[0]) as i32, f(&pr[1]) as i32);
            let h = (0..m.nh as i32).find(|&h| !m.he_dead(h) && m.half_edge_vertex(h) == a && m.head(h) == b).expect("sharp edge");
            m.set_edge_flag(h, FL_SHARP, true);
        }
    }
    m
}
fn arrays_check(what: &str, m: &Mesh, want: &Value) {
    let a = m.to_arrays();
    assert_eq!((a.nv as f64, a.nf as f64), (f(&want["nv"]), f(&want["nf"])), "{what} sizes");
    chk(&format!("{what} p"), &a.p, &want["p"], 1e-9);
    chk(&format!("{what} fc"), &i32s(&a.fc), &want["fc"], 1e-12);
    chk(&format!("{what} fi"), &i32s(&a.fi), &want["fi"], 1e-12);
    chk(&format!("{what} fm"), &i32s(&a.fm), &want["fm"], 1e-12);
}
fn segs(v: &Value) -> Vec<[f64; 6]> {
    v.as_array().unwrap().iter().map(|s| [f(&s[0]), f(&s[1]), f(&s[2]), f(&s[3]), f(&s[4]), f(&s[5])]).collect()
}
fn faces_of(v: &Value) -> Vec<Vec<usize>> {
    v.as_array().unwrap().iter().map(|fc| fc.as_array().unwrap().iter().map(|x| f(x) as usize).collect()).collect()
}
fn flat(v: &Value) -> Vec<f64> {
    nums(v)
}

#[test]
fn generator_and_small_maths_match_js() {
    let d = data();
    for (g, w) in d["rngSeeds"].as_array().unwrap().iter().zip(d["rng"].as_array().unwrap()) {
        let mut r = rng(f(g));
        for k in 0..6 {
            assert_eq!(r.next(), f(&w[k]), "rng seed {g} #{k}");
        }
    }
    for c in d["shuffled"].as_array().unwrap() {
        let mut r = rng(f(&c["seed"]));
        let got = shuffled(f(&c["n"]) as usize, &mut r);
        assert_eq!(got.iter().map(|&x| x as f64).collect::<Vec<_>>(), nums(&c["out"]));
    }
    for c in d["turn"].as_array().unwrap() {
        let (k, t) = turn_match(p3(&c["a"]), p3(&c["b"]), p3(&c["n"]));
        assert_eq!(k as f64, f(&c["k"]));
        if f(&c["k"]) as usize <= 3 && c["t"].as_array().is_some_and(|a| a.iter().any(|x| f(x) != 0.0)) {
            for i in 0..3 {
                assert!(near(t[i], f(&c["t"][i]), 1e-15), "turned {i}");
            }
        }
    }
    for c in d["solve3"].as_array().unwrap() {
        let m = nums(&c["M"]);
        let mut a = [0.0; 9];
        a.copy_from_slice(&m);
        let r = nums(&c["R"]);
        let out = solve3(&a, &[r[0], r[1], r[2]]);
        for i in 0..3 {
            assert!(near(out[i], f(&c["out"][i]), 1e-12), "solve3 {i}");
        }
    }
    for c in d["tangent"].as_array().unwrap() {
        let n = p3(&c["n"]);
        let t = tangent(&n, 0, p3(&c["v"]));
        for i in 0..3 {
            assert!(near(t[i], f(&c["out"][i]), 1e-12), "tangent {i}: {:?} vs {}", t, c["out"]);
        }
    }
}

fn level_check(what: &str, l: &cc_m3d::mesh_quad_field::Level, w: &Value) {
    if !w["nv"].is_null() {
        assert_eq!(l.nv as f64, f(&w["nv"]), "{what} nv");
    }
    chk(&format!("{what} pos"), &l.pos, &w["pos"], 1e-9);
    chk(&format!("{what} normal"), &l.normal, &w["normal"], 1e-9);
    chk(&format!("{what} area"), &l.area, &w["area"], 1e-9);
    chk(&format!("{what} nbr"), &us(&l.nbr), &w["nbr"], 1e-12);
    chk(&format!("{what} nbrStart"), &us(&l.nbr_start), &w["nbrStart"], 1e-12);
    chk(&format!("{what} border"), &u8s(&l.border), &w["border"], 1e-12);
}

#[test]
fn field_and_grid_match_js_on_six_shapes() {
    let d = data();
    for run in d["shapeRuns"].as_array().unwrap() {
        let name = run["name"].as_str().unwrap();
        let m = shape(&d, name);
        let g = &d["shapes"][name];
        // weld and splitLong on the shape's own points
        let pos: Vec<f64> = g["pts"].as_array().unwrap().iter().flat_map(|p| nums(p)).collect();
        let tri: Vec<usize> = g["faces"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|fc| {
                let a = nums(fc);
                if a.len() == 3 {
                    vec![a[0] as usize, a[1] as usize, a[2] as usize]
                } else {
                    vec![a[0] as usize, a[1] as usize, a[2] as usize, a[0] as usize, a[2] as usize, a[3] as usize]
                }
            })
            .collect();
        let mut pos2 = pos.clone();
        pos2.extend(pos.iter().enumerate().map(|(i, x)| x + if i % 5 == 0 { 3e-10 } else { 0.0 }));
        let off = pos.len() / 3;
        let mut tri2 = tri.clone();
        tri2.extend(tri.iter().map(|x| x + off));
        let w = weld(&pos2, &tri2, 1e-9);
        chk(&format!("{name} weld pos"), &w.pos, &run["weld"]["pos"], 1e-9);
        chk(&format!("{name} weld tri"), &us(&w.tri), &run["weld"]["tri"], 1e-12);
        chk(&format!("{name} weld map"), &us(&w.map), &run["weld"]["map"], 1e-12);
        let sp = split_long(&pos, &tri, 0.2, 4e6);
        chk(&format!("{name} split pos"), &sp.0, &run["split"]["pos"], 1e-9);
        chk(&format!("{name} split tri"), &us(&sp.1), &run["split"]["tri"], 1e-12);
        // prepare
        let n = f(&run["N"]);
        let w0 = prepare(&m, 0.0, n).unwrap();
        assert!(near(w0.surface_area, f(&run["area0"]), 1e-9), "{name} area0");
        let s = (w0.surface_area / n).sqrt();
        assert!(near(s, f(&run["s"]), 1e-9), "{name} s");
        let work = prepare(&m, s, n).unwrap();
        let ww = &run["work"];
        assert_eq!(work.l.nv as f64, f(&run["nv"]), "{name} work nv");
        level_check(&format!("{name} work"), &work.l, ww);
        chk(&format!("{name} work tri"), &us(&work.tri), &ww["tri"], 1e-12);
        assert!(near(work.size, f(&ww["size"]), 1e-12) && near(work.surface_area, f(&ww["surfaceArea"]), 1e-9), "{name} size/area");
        chk(&format!("{name} surface pos"), &work.surface_pos, &ww["surface"]["pos"], 1e-9);
        chk(&format!("{name} surface tri"), &us(&work.surface_tri), &ww["surface"]["tri"], 1e-12);
        let lv = build_levels(&work);
        assert_eq!(lv.len(), run["levels"].as_array().unwrap().len(), "{name} level count");
        for (k, (l, w)) in lv.iter().zip(run["levels"].as_array().unwrap()).enumerate() {
            level_check(&format!("{name} level {k}"), l, w);
            if k > 0 {
                chk(&format!("{name} level {k} child"), &i32s(&l.child), &w["child"], 1e-12);
            }
        }
        let cu = curvature(&work.l, s, work.size);
        chk(&format!("{name} curvature d"), &cu.d, &run["curv"]["d"], 1e-9);
        chk(&format!("{name} curvature w"), &cu.w, &run["curv"]["w"], 1e-9);
        // segments, field, positions
        let seg = source_segments(&work, &m, true);
        assert_eq!(seg.border.len(), run["seg"]["border"].as_array().unwrap().len(), "{name} border segs");
        for (a, b) in seg.border.iter().zip(segs(&run["seg"]["border"])) {
            for k in 0..6 {
                assert!(near(a[k], b[k], 1e-12), "{name} border seg");
            }
        }
        assert_eq!(seg.sharp.len(), run["seg"]["sharp"].as_array().unwrap().len(), "{name} sharp segs");
        for (a, b) in seg.sharp.iter().zip(segs(&run["seg"]["sharp"])) {
            for k in 0..6 {
                assert!(near(a[k], b[k], 1e-12), "{name} sharp seg");
            }
        }
        let sharp_edges: Vec<Seg> = seg.sharp.iter().map(|g| Seg { a: [g[0], g[1], g[2]], b: [g[3], g[4], g[5]] }).collect();
        let guides: Vec<Seg> = run["guides"].as_array().unwrap().iter().map(|g| Seg { a: p3(&g["a"]), b: p3(&g["b"]) }).collect();
        let mut fld = cross_field(&work, &FieldOpts { edge: s, guides: &guides, sharp_edges: &sharp_edges, seed: 3.0, pull: 1.0 });
        let fw = &run["field"];
        assert_eq!(fld.singular as f64, f(&fw["singular"]), "{name} singular");
        chk(&format!("{name} dir"), &fld.dir, &fw["dir"], 1e-9);
        for (k, w) in fw["fixed"].as_array().unwrap().iter().enumerate() {
            chk(&format!("{name} fixed {k}"), &u8s(&fld.fixed[k]), w, 1e-12);
        }
        for (k, w) in fw["levels"].as_array().unwrap().iter().enumerate() {
            chk(&format!("{name} cross {k}"), &fld.levels[k].o, w, 1e-9);
        }
        for (k, w) in fw["fixDir"].as_array().unwrap().iter().enumerate() {
            chk(&format!("{name} fixDir {k}"), &fld.fix_dir[k], w, 1e-9);
        }
        for (k, w) in fw["curvw"].as_array().unwrap().iter().enumerate() {
            chk(&format!("{name} curvw {k}"), &fld.curv[k].w, w, 1e-9);
        }
        chk(&format!("{name} fixPos"), &fld.levels[0].fix_pos, &fw["fixPos"], 1e-9);
        let p = position_field(&mut fld, s, 3.0);
        chk(&format!("{name} p"), &p, &run["p"], 1e-9);
        for (k, w) in run["pLevels"].as_array().unwrap().iter().enumerate() {
            chk(&format!("{name} fixPos level {k}"), &fld.levels[k].fix_pos, w, 1e-9);
        }
        let gr = read_grid(&work, &fld.levels[0].o, &p, s);
        assert_eq!(gr.nc as f64, f(&run["grid"]["nc"]), "{name} clusters");
        chk(&format!("{name} grid P"), &gr.p, &run["grid"]["P"], 1e-9);
        chk(&format!("{name} grid nrm"), &gr.nrm, &run["grid"]["nrm"], 1e-9);
        let want_edges: Vec<(usize, usize)> =
            run["grid"]["edges"].as_array().unwrap().iter().map(|e| (f(&e[0]) as usize, f(&e[1]) as usize)).collect();
        assert_eq!(gr.edges, want_edges, "{name} grid edges");
        let bf = build_faces(&gr);
        assert_eq!(bf.faces, faces_of(&run["bf"]["faces"]), "{name} faces");
        assert_eq!(bf.holes as f64, f(&run["bf"]["holes"]), "{name} holes");
        assert_eq!(u8s(&bf.alive), nums(&run["bf"]["alive"]), "{name} alive");
    }
    // graph_of is reached through prepare; a bare triangle checks the unwelded entry point as well
    let l = graph_of(vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0], &[0, 1, 2]);
    assert_eq!((l.nv, l.border.iter().filter(|&&b| b != 0).count()), (3, 3));
}

#[test]
fn quad_remesh_matches_js() {
    let d = data();
    for c in d["remesh"].as_array().unwrap() {
        let name = c["shape"].as_str().unwrap();
        let m = shape(&d, name);
        let what = format!("{name} {}", c["opts"]);
        let r = quad_remesh(&m, &c["opts"]).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(
            (r.faces as f64, r.quads as f64, r.tris as f64, r.runs as f64),
            (f(&c["faces"]), f(&c["quads"]), f(&c["tris"]), f(&c["runs"])),
            "{what} counts"
        );
        assert!(near(r.edge, f(&c["edge"]), 1e-9), "{what} edge {} vs {}", r.edge, c["edge"]);
        assert_eq!(
            r.notes,
            c["notes"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>(),
            "{what} notes"
        );
        arrays_check(&what, &r.mesh, &c["mesh"]);
    }
    // selected edges and guides, some of them refused
    let g = &d["remeshGuided"];
    let m = shape(&d, "plate");
    let mut opts = g["opts"].clone();
    opts["guides"][2]["b"][2] = Value::Null;
    let r = quad_remesh(&m, &opts).unwrap();
    assert_eq!(
        (r.faces as f64, r.quads as f64, r.tris as f64, r.runs as f64),
        (f(&g["faces"]), f(&g["quads"]), f(&g["tris"]), f(&g["runs"]))
    );
    assert!(near(r.edge, f(&g["edge"]), 1e-9));
    arrays_check("guided", &r.mesh, &g["mesh"]);
}

#[test]
fn quad_options_are_cleaned_as_in_js() {
    let d = data();
    let m = shape(&d, "plate");
    for c in d["clean"].as_array().unwrap() {
        let x = if c["x"].as_str() == Some("undef") { Value::Null } else { c["x"].clone() };
        let want_err = c["error"].as_str();
        match (quad_remesh(&m, &x), want_err) {
            (Err(e), Some(w)) => assert_eq!(e.code(), w, "{x}"),
            (Ok(r), None) => assert_eq!(r.faces as f64, f(&c["faces"]), "{x}"),
            (Err(e), None) => panic!("{x}: {e:?}"),
            (Ok(_), Some(w)) => panic!("{x}: JS refused with {w}"),
        }
    }
    let mut empty = shape(&d, "plate");
    let all: Vec<i32> = (0..empty.nf as i32).collect();
    empty.remove_faces(&all, false);
    assert_eq!(clean_quad_opts(&serde_json::json!({"faces": 50}), &empty), Err("empty"));
    assert_eq!(quad_remesh(&empty, &serde_json::json!({"faces": 50})).err().map(|e| e.code()), Some(d["cleanEmpty"].as_str().unwrap()));
    assert_eq!(QuadError::Count.code(), "count");
}

#[test]
fn polygon_and_face_helpers_match_js() {
    let d = data();
    let ek = |a: usize, b: usize| -> f64 { (a * 4294967296 + b) as f64 };
    for c in d["cut"].as_array().unwrap() {
        let p = flat(&c["P"]);
        let poly: Vec<usize> = nums(&c["poly"]).iter().map(|&x| x as usize).collect();
        let mut out = vec![];
        cut_polygon(&poly, &p, &mut out, None);
        assert_eq!(out, faces_of(&c["out"]), "cutPolygon {}", poly.len());
        let mut taken: HashSet<u64> = HashSet::new();
        for k in nums(&c["taken0"]) {
            taken.insert(k as u64);
        }
        let mut out2 = vec![];
        cut_polygon(&poly, &p, &mut out2, Some(&mut taken));
        assert_eq!(out2, faces_of(&c["out2"]), "cutPolygon with taken {}", poly.len());
        let mut got: Vec<f64> = taken.iter().map(|&k| k as f64).collect();
        got.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(got, nums(&c["taken1"]), "taken after");
        let _ = ek(0, 0);
    }
    for c in d["joinOdd"].as_array().unwrap() {
        let got = join_odd(faces_of(&c["polys"]), &flat(&c["P"]));
        assert_eq!(got, faces_of(&c["out"]), "joinOdd");
    }
    for c in d["quadScore"].as_array().unwrap() {
        let p = flat(&c["P"]);
        assert!(near(quad_score(&[0, 1, 2, 3], &p), f(&c["s"]), 1e-12), "quadScore");
        assert!(near(quad_score(&[3, 2, 1, 0], &p), f(&c["s2"]), 1e-12), "quadScore reversed");
    }
    for c in d["joinTri"].as_array().unwrap() {
        assert_eq!(join_triangles(faces_of(&c["faces"]), &flat(&c["P"])), faces_of(&c["out"]), "joinTriangles");
    }
    for c in d["holes"].as_array().unwrap() {
        let p = flat(&c["P"]);
        let border = c["border"].as_bool().unwrap();
        let bn = move |_: f64, _: f64, _: f64| if border { 0.1 } else { 5.0 };
        let mut notes = vec![];
        let got = close_holes(faces_of(&c["faces"]), &p, &bn, f(&c["s"]), &mut notes);
        assert_eq!(got, faces_of(&c["out"]), "closeHoles {}", c["nloop"]);
        assert_eq!(notes, c["notes"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect::<Vec<_>>());
    }
    for c in d["holds"].as_array().unwrap() {
        assert_eq!(holds_together(&faces_of(&c["f"])), c["out"].as_bool().unwrap(), "holdsTogether {}", c["f"]);
    }
}

#[test]
fn segment_index_and_weld_match_js() {
    let d = data();
    for c in d["segIdx"].as_array().unwrap() {
        let idx = segment_index(&segs(&c["segs"]), f(&c["cell"]));
        for q in c["qs"].as_array().unwrap() {
            let p = p3(&q["p"]);
            let reach = if q["reach"].is_null() { 1 } else { f(&q["reach"]) as i64 };
            let got = idx.query(p[0], p[1], p[2], reach);
            match (&q["out"], got) {
                (Value::Null, None) => {}
                (w, Some(g)) => {
                    for k in 0..4 {
                        assert!(near(g[k], f(&w[k]), 1e-12), "segmentIndex {k}");
                    }
                }
                (w, None) => panic!("segmentIndex: JS found {w}"),
            }
        }
    }
    for c in d["weldCo"].as_array().unwrap() {
        let (pts, faces) = weld_coincident(flat(&c["pts"]), faces_of(&c["faces"]), f(&c["tol"]));
        assert_eq!(faces, faces_of(&c["outFaces"]), "weldCoincident faces");
        let want = flat(&c["outPts"]);
        assert_eq!(pts.len(), want.len(), "weldCoincident points");
        for (a, b) in pts.iter().zip(&want) {
            assert!(near(*a, *b, 1e-15), "weldCoincident point");
        }
    }
}

#[test]
fn quad_job_wraps_the_remesh_as_in_js() {
    use cc_m3d::mesh_quad::{QuadJob, quad_job};
    let d = data();
    let m = shape(&d, "sphereQuad");
    let arrays = m.to_arrays();
    assert!(matches!(quad_job(&arrays, &serde_json::json!({"faces": 40}), Some(&|| true)), Ok(QuadJob::Cancelled)));
    assert!(matches!(quad_job(&arrays, &serde_json::json!({"faces": 5}), None), Ok(QuadJob::Error("count"))));
    assert!(matches!(quad_job(&arrays, &Value::Null, None), Ok(QuadJob::Error("count"))));
    // the same run as the oracle's `sphereQuad` / faces 40 / sharp false
    let want = d["remesh"].as_array().unwrap().iter().find(|c| c["shape"] == "sphereQuad" && c["opts"]["faces"] == 40).unwrap();
    match quad_job(&arrays, &serde_json::json!({"faces": 40, "sharp": false}), None).unwrap() {
        QuadJob::Done { faces, quads, tris, runs, notes, mesh, .. } => {
            assert_eq!(
                (faces as f64, quads as f64, tris as f64, runs as f64),
                (f(&want["faces"]), f(&want["quads"]), f(&want["tris"]), f(&want["runs"]))
            );
            assert_eq!(notes, vec!["filled".to_string()]);
            assert_eq!(mesh.nf as f64, f(&want["mesh"]["nf"]));
        }
        other => panic!("{other:?}"),
    }
}
