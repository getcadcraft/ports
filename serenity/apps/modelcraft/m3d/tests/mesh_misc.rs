//! Oracle from node with app/mesh/{paint,paint-export,relief,select,sculpt-tool,ops}.js and app/mesh.js at modelcraft-0.16.0:
//!   node misc_oracle.mjs > tests/data/mesh_misc_oracle.json
//! (asSet, blendCorner, rotateAbout and selectFaces are not exported by the JavaScript: the script holds verbatim copies.)
//! Covers: edgeWeight and the Linear brush edge in dabs, facesInBand, brushedTriangles, selectFaces, symAxes, rotateAbout,
//! asSet, blendCorner, the woodgrain pattern (grain, grainSetup), reliefPart and relief with weights and `part`.
use cc_m3d::mesh_edit_tool::{rotate_about, select_faces};
use cc_m3d::mesh_ops::{as_set, blend_corner};
use cc_m3d::mesh_paint::{PaintDab, Painter, brushed_triangles, edge_weight, faces_in_band};
use cc_m3d::mesh_relief::{PATTERNS_016, grain, grain_setup, height, period, relief_with};
use cc_m3d::mesh_sculpt::sym_axes;
use cc_m3d::mesh_select::MeshSelection;
use cc_m3d::mesh_ws::{Mesh, MeshArrays};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/mesh_misc_oracle.json")).expect("oracle json")
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn near(a: f64, b: f64, rel: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= rel * (1.0 + b.abs())
}
fn sum_check(what: &str, a: &[f64], want: &Value, rel: f64) {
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
fn i2f<T: Copy + Into<f64>>(v: &[T]) -> Vec<f64> {
    v.iter().map(|x| (*x).into()).collect()
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn grid(g: &Value) -> Mesh {
    let pts: Vec<[f64; 3]> = g["pts"].as_array().unwrap().iter().map(p3).collect();
    let faces: Vec<Vec<i32>> =
        g["faces"].as_array().unwrap().iter().map(|fc| fc.as_array().unwrap().iter().map(|x| f(x) as i32).collect()).collect();
    Mesh::from_lists(&pts, &faces).unwrap()
}
fn arrays_check(what: &str, a: &MeshArrays, want: &Value) {
    assert_eq!((a.nv as f64, a.nf as f64), (f(&want["nv"]), f(&want["nf"])), "{what} sizes");
    sum_check(&format!("{what} p"), &a.p, &want["p"], 1e-9);
    sum_check(&format!("{what} fc"), &i2f(&a.fc), &want["fc"], 1e-9);
    sum_check(&format!("{what} fi"), &i2f(&a.fi), &want["fi"], 1e-9);
    sum_check(&format!("{what} fm"), &i2f(&a.fm), &want["fm"], 1e-9);
}

#[test]
fn small_helpers_match_js() {
    let d = data();
    let mut s: Vec<f64> = as_set(&[3, 1, 3, 2, 1]).into_iter().map(f64::from).collect();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut want: Vec<f64> = d["asSet"].as_array().unwrap().iter().map(f).collect();
    want.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(s, want);
    for (got, w) in [blend_corner(4, 9, 0.25), blend_corner(0, 1, 0.0), blend_corner(2, 3, 1.0)].iter().zip(d["blend"].as_array().unwrap())
    {
        for k in 0..2 {
            assert_eq!(f64::from(got[k].0), f(&w[k][0]));
            assert!(near(got[k].1, f(&w[k][1]), 1e-15));
        }
    }
    for c in d["rot"].as_array().unwrap() {
        let q = rotate_about(p3(&c["p"]), p3(&c["c"]), p3(&c["k"]), f(&c["a"]));
        for k in 0..3 {
            assert!(near(q[k], f(&c["out"][k]), 1e-12), "rotateAbout {k}: {} vs {}", q[k], c["out"][k]);
        }
    }
    for c in d["sym"].as_array().unwrap() {
        let s = if c["s"].as_str() == Some("undef") { Value::Null } else { c["s"].clone() };
        assert_eq!(sym_axes(&s), c["out"].as_str().unwrap(), "symAxes {s}");
    }
}

#[test]
fn paint_matches_js() {
    let d = data();
    for c in d["edgeWeight"].as_array().unwrap() {
        let e = if c["e"].as_str() == Some("undef") { "" } else { c["e"].as_str().unwrap() };
        // the JavaScript's undefined edge takes the soft falloff, as an empty one does here
        assert!(near(edge_weight(e, f(&c["x"]), f(&c["w"])), f(&c["out"]), 1e-15), "edgeWeight {} {} {}", c["e"], c["x"], c["w"]);
    }
    for c in d["dabs"].as_array().unwrap() {
        let mut m = grid(&d["grid"]);
        let mut p = Painter::new(&m);
        p.stroke_start();
        let z = 0.3 * 1.5f64.sin() * 1.0f64.cos();
        p.dab(
            &mut m,
            &PaintDab {
                p: [0.5, 0.5, z],
                r: 0.35,
                strength: 0.8,
                mode: "paint".into(),
                color: Some([1.0, 0.2, 0.1, 1.0]),
                edge: "soft".into(),
                ..Default::default()
            },
        );
        p.stroke_start();
        let n = p.dab(
            &mut m,
            &PaintDab {
                p: [0.45, 0.55, 0.2],
                r: 0.3,
                strength: 0.7,
                mode: c["mode"].as_str().unwrap().into(),
                color: Some([0.1, 0.3, 0.9, 1.0]),
                edge: c["edge"].as_str().unwrap().into(),
                ..Default::default()
            },
        );
        assert_eq!(n as f64, f(&c["n"]), "dab count {} {}", c["edge"], c["mode"]);
        let a = m.attr_array("color").unwrap();
        sum_check(&format!("dab {} {}", c["edge"], c["mode"]), &a[..m.nh * 4], &c["color"], 1e-6);
    }
    let mut m = grid(&d["grid"]);
    m.remove_faces(&[3, 10], false);
    let w: Vec<f64> = d["bandW"].as_array().unwrap().iter().map(f).collect();
    let mut wm = [0.0; 16];
    wm.copy_from_slice(&w);
    let id = [1.0, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    for c in d["band"].as_array().unwrap() {
        let want = |k: &str| c[k].as_array().unwrap().iter().map(|x| f(x) as i32).collect::<Vec<_>>();
        assert_eq!(faces_in_band(&m, &wm, f(&c["a"]), f(&c["b"])), want("out"), "band {} {}", c["a"], c["b"]);
        assert_eq!(faces_in_band(&m, &id, f(&c["a"]), f(&c["b"])), want("id"));
    }
    // brushedTriangles
    let mut m = grid(&d["grid"]);
    let mut p = Painter::new(&m);
    p.stroke_start();
    p.dab(
        &mut m,
        &PaintDab {
            p: [0.3, 0.3, 0.1],
            r: 0.25,
            strength: 1.0,
            mode: "paint".into(),
            color: Some([0.8, 0.1, 0.1, 1.0]),
            edge: "hard".into(),
            ..Default::default()
        },
    );
    p.dab(
        &mut m,
        &PaintDab {
            p: [0.8, 0.7, 0.1],
            r: 0.2,
            strength: 0.6,
            mode: "paint".into(),
            color: Some([0.1, 0.8, 0.2, 1.0]),
            edge: "soft".into(),
            ..Default::default()
        },
    );
    let i1 = m.paint_index("#e0a040").unwrap();
    m.set_face_mat(9, i1);
    let i2 = m.paint_index("#102030").unwrap();
    m.set_face_mat(10, i2);
    let base = |f: i32| -> Option<String> {
        if f % 3 == 0 {
            Some("#336699".into())
        } else if f == 10 {
            Some("bad".into())
        } else {
            None
        }
    };
    let r = brushed_triangles(&m, &base).unwrap();
    assert_eq!(r.t.n as f64, f(&d["brushed"]["n"]));
    let want: Vec<Option<&str>> = d["brushed"]["hex"].as_array().unwrap().iter().map(|x| x.as_str()).collect();
    assert_eq!(r.hex.iter().map(|x| x.as_deref()).collect::<Vec<_>>(), want, "brushed hex");
    assert!(d["brushed"]["none"].is_null() && d["brushed"]["nocolor"].is_null());
    assert!(brushed_triangles(&grid(&d["grid"]), &base).is_none());
    let plain = brushed_triangles(&m, &|_| None).unwrap();
    let want: Vec<Option<&str>> = d["brushedPlain"]["hex"].as_array().unwrap().iter().map(|x| x.as_str()).collect();
    assert_eq!(plain.hex.iter().map(|x| x.as_deref()).collect::<Vec<_>>(), want, "brushed hex without bases");
    // a stand-in paint keeps the face's paint
    let mut q = grid(&d["grid"]);
    q.add_attr("color", cc_m3d::mesh_ws::Domain::Corner, 4, cc_m3d::mesh_ws::AttrType::F32, 1.0).unwrap();
    for (face, rgb) in [(0, [0.5, 0.5, 0.5]), (1, [0.2, 0.9, 0.3])] {
        for h in q.face_corners(face) {
            q.set_attr("color", h, &[rgb[0], rgb[1], rgb[2], 1.0]).unwrap();
        }
    }
    let i = q.paint_index("#bcbcbc").unwrap();
    q.set_face_mat(0, i);
    let r2 = brushed_triangles(&q, &|_| Some("#ffffff".into()));
    let want: Vec<Option<&str>> = d["standin"]["hex"].as_array().unwrap().iter().map(|x| x.as_str()).collect();
    assert_eq!(r2.unwrap().hex.iter().map(|x| x.as_deref()).collect::<Vec<_>>(), want, "stand-in hex");
}

#[test]
fn select_faces_matches_js() {
    let d = data();
    for c in d["select"].as_array().unwrap() {
        let m = grid(&d["grid"]);
        let mut s = MeshSelection::new(&m, c["mode"].as_str().unwrap());
        s.v[0] = 1;
        s.f[3] = 1;
        let fs: Option<Vec<i32>> = c["faces"].as_array().map(|a| a.iter().map(|x| f(x) as i32).collect());
        let vs: Option<Vec<i32>> = c["verts"].as_array().map(|a| a.iter().map(|x| f(x) as i32).collect());
        select_faces(&mut s, &m, fs.as_deref(), vs.as_deref());
        sum_check(&format!("select {} v", c["mode"]), &i2f(&s.v[..m.nv]), &c["v"], 1e-12);
        sum_check(&format!("select {} e", c["mode"]), &i2f(&s.e[..m.nh]), &c["e"], 1e-12);
        sum_check(&format!("select {} f", c["mode"]), &i2f(&s.f[..m.nf]), &c["f"], 1e-12);
    }
}

#[test]
fn woodgrain_and_relief_part_match_js() {
    let d = data();
    assert_eq!(PATTERNS_016.to_vec(), d["patterns"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect::<Vec<_>>());
    assert_eq!(period("woodgrain").to_vec(), d["period"].as_array().unwrap().iter().map(f).collect::<Vec<_>>());
    for c in d["wood"].as_array().unwrap() {
        let seed = f(&c["seed"]) as i32;
        let mut row = vec![];
        for i in 0..40 {
            let fi = f64::from(i);
            let sharp = if i % 3 != 0 { 0.0 } else { 0.5 };
            for (u, v) in [(fi * 0.173, fi * 0.071), (-fi * 0.31, fi * 0.19 + 0.5), (fi * 0.5, 1e-3 * fi)] {
                row.push(height("woodgrain", u, v, sharp, seed, None));
            }
        }
        sum_check(&format!("woodgrain seed {seed}"), &row, &c["h"], 1e-9);
        assert!(near(grain(0.3, 0.4, seed), height("woodgrain", 0.3, 0.4, 0.0, seed, None), 1e-15));
        let g = grain_setup(seed);
        assert!(g.n == 1 || g.n == 2);
    }
    for c in d["relief"].as_array().unwrap() {
        let m = grid(&d["shapes"][c["shape"].as_str().unwrap()]);
        let wf = |mm: &Mesh| -> Vec<f64> {
            (0..mm.nv).map(|v| (0.5 + 0.8 * mm.pos(v as i32)[0] - 0.3 * mm.pos(v as i32)[1]).clamp(0.0, 1.0)).collect()
        };
        let w: Option<&dyn Fn(&Mesh) -> Vec<f64>> = if c["weights"].as_bool().unwrap() { Some(&wf) } else { None };
        let r = relief_with(&m, &c["params"], None, w);
        let what = format!("relief {} {}", c["shape"], c["params"]);
        arrays_check(&what, &r.mesh.to_arrays(), &c["mesh"]);
        assert!(near(r.edge, f(&c["edge"]), 1e-9) && near(r.longest, f(&c["longest"]), 1e-9), "{what} edge");
        assert_eq!(r.no_uv, c["noUV"].as_bool().unwrap());
        assert_eq!(r.ball.is_some(), !c["ball"].is_null(), "{what} ball");
        match (&r.part, &c["part"]) {
            (Some(pm), w) if !w.is_null() => arrays_check(&format!("{what} part"), &pm.to_arrays(), w),
            (None, w) => assert!(w.is_null(), "{what}: JS made a part"),
            _ => panic!("{what}: part presence"),
        }
    }
}
