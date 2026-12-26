//! Oracle from node with app/grow/{rand,blades,branching,fur,fur-grown,grow-mesh}.js and app/mesh.js at modelcraft-0.16.0:
//!   node grow_oracle.mjs > tests/data/grow_oracle.json   (imports the JavaScript modules named above; inputs are in the
//!   JSON). Arrays are compared by count, sum, an index-weighted sum and the first and last six values; `f32` arrays
//!   (fur points) with a relative 2e-7, everything else at 1e-9.
use cc_m3d::grow::*;
use cc_m3d::grow_fur::*;
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/grow_oracle.json")).expect("oracle json")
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
    let first = want["f"].as_array().unwrap();
    let last = want["l"].as_array().unwrap();
    for (k, x) in first.iter().enumerate() {
        assert!(near(a[k], f(x), rel), "{what} first[{k}] {} vs {x}", a[k]);
    }
    for (k, x) in last.iter().enumerate() {
        assert!(near(a[a.len() - last.len() + k], f(x), rel), "{what} last[{k}]");
    }
}
fn i2f(v: &[i32]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}
fn f32s(v: &[f32]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}
fn arrays_check(what: &str, a: &FaceArrays, want: &Value) {
    assert_eq!(a.nv as f64, f(&want["nv"]), "{what} nv");
    assert_eq!(a.nf as f64, f(&want["nf"]), "{what} nf");
    assert_eq!(a.triangles as f64, f(&want["triangles"]), "{what} triangles");
    sum_check(&format!("{what} p"), &a.p, &want["p"], 1e-9);
    sum_check(&format!("{what} fc"), &i2f(&a.fc), &want["fc"], 1e-9);
    sum_check(&format!("{what} fi"), &i2f(&a.fi), &want["fi"], 1e-9);
    sum_check(&format!("{what} fm"), &i2f(&a.fm), &want["fm"], 1e-9);
    let paints: Vec<&str> = want["paints"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert_eq!(a.paints.iter().map(String::as_str).collect::<Vec<_>>(), paints, "{what} paints");
}
/// JSON equality, numbers at 1e-9; a JS NaN written as null equals a missing/NaN number.
fn jeq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => near(x.as_f64().unwrap(), y.as_f64().unwrap(), 1e-9),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| jeq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| jeq(v, w))),
        _ => a == b,
    }
}

#[test]
fn rng_matches_js() {
    for c in data()["rng"].as_array().unwrap() {
        let mut r = rng(f(&c["seed"]));
        for (i, w) in c["v"].as_array().unwrap().iter().enumerate() {
            assert!(near(r.next(), f(w), 1e-15), "seed {} draw {i}", c["seed"]);
        }
    }
}

#[test]
fn blades_match_js() {
    for c in data()["blades"].as_array().unwrap() {
        let g = grow_blades(&c["in"]);
        arrays_check("blades", &g.arrays, &c["out"]);
        assert_eq!(g.blades as f64, f(&c["out"]["blades"]), "blades count");
        assert!(near(g.wanted, f(&c["out"]["wanted"]), 1e-9), "wanted");
        assert!(near(g.area, f(&c["out"]["area"]), 1e-9), "area");
        match clean_blades(&c["in"]) {
            Some(b) => assert!(jeq(&b.to_json(), &c["clean"]), "clean {} vs {}", b.to_json(), c["clean"]),
            None => assert!(c["clean"].is_null(), "clean should be null: {}", c["clean"]),
        }
    }
}

#[test]
fn plants_match_js() {
    for c in data()["plants"].as_array().unwrap() {
        let g = grow_plant(&c["in"]);
        arrays_check(&format!("plant {}", c["in"]["preset"]), &g.arrays, &c["out"]);
        assert_eq!(g.wood_faces as f64, f(&c["out"]["woodFaces"]), "woodFaces");
        assert_eq!(g.branches as f64, f(&c["out"]["branches"]), "branches");
        assert_eq!(g.leaves as f64, f(&c["out"]["leaves"]), "leaves");
        match clean_plant(&c["in"]) {
            Some(b) => assert!(jeq(&b.to_json(), &c["clean"]), "clean {} vs {}", b.to_json(), c["clean"]),
            None => assert!(c["clean"].is_null()),
        }
    }
}

#[test]
fn grow_mesh_and_clean_grow_match_js() {
    let d = data();
    for c in d["growmesh"].as_array().unwrap() {
        let g = grow_mesh(&c["in"]);
        assert_eq!(g.mesh.face_count() as f64, f(&c["faces"]), "faces");
        assert_eq!(g.mesh.vertex_count() as f64, f(&c["nv"]), "verts");
        assert_eq!(g.triangles as f64, f(&c["triangles"]));
        assert_eq!(g.blades.map(|x| x as f64), c["blades"].as_f64());
        assert_eq!(g.branches.map(|x| x as f64), c["branches"].as_f64());
        assert_eq!(g.leaves.map(|x| x as f64), c["leaves"].as_f64());
        assert_eq!(g.wanted.is_some(), !c["wanted"].is_null());
    }
    for c in d["clean"].as_array().unwrap() {
        let r = clean_grow(&c["in"]).map(|g| match g {
            Grow::Plant(p) => p.to_json(),
            Grow::Blades(b) => b.to_json(),
        });
        match r {
            Some(v) => assert!(jeq(&v, &c["out"])),
            None => assert!(c["out"].is_null()),
        }
    }
}

#[test]
fn sheet_matches_js() {
    let d = data();
    let mut fa = Faces::new(vec!["a".into()]);
    let a = fa.point(0.0, 0.0, 0.0);
    let b = fa.point(1.0, 0.0, 0.0);
    let c = fa.point(0.0, 1.0, 0.0);
    let dd = fa.point(1.0, 1.0, 0.0);
    fa.sheet(&[vec![a, b, c], vec![b, dd, c]], 0, [0.0, 0.0, 1.0], 0.1);
    fa.face(vec![a, b], 0);
    arrays_check("sheet", &fa.arrays(), &d["sheet"]);
}

fn mesh_of(name: &str, maps: &Value, shown: bool) -> Mesh {
    let (pts, faces): (Vec<[f64; 3]>, Vec<Vec<i32>>) = match name {
        "quad" => (vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]], vec![vec![0, 1, 2, 3]]),
        "tetra" => {
            (vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], vec![vec![0, 2, 1], vec![0, 1, 3], vec![1, 2, 3], vec![2, 0, 3]])
        }
        _ => (
            vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]],
            vec![vec![0, 3, 2, 1], vec![4, 5, 6, 7], vec![0, 1, 5, 4], vec![1, 2, 6, 5], vec![2, 3, 7, 6], vec![3, 0, 4, 7]],
        ),
    };
    let pts: Vec<[f64; 3]> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| if shown { [p[0] + 0.1 * (i as f64).sin(), p[1] * 1.3, p[2] + 0.2 * (i % 2) as f64] } else { *p })
        .collect();
    let mut m = Mesh::from_lists(&pts, &faces).unwrap();
    for n in maps.as_array().unwrap() {
        let n = n.as_str().unwrap();
        m.add_attr(n, Domain::Vertex, 1, AttrType::F32, 0.0).unwrap();
        let vals: [f64; 4] = if n == "fur.length" && maps.as_array().unwrap().len() == 2 {
            [1., 0.5, 0.2, 0.]
        } else if n == "fur.density" {
            [1., 1., 0.5, 0.1]
        } else {
            [0.01; 4]
        };
        for v in 0..m.nv {
            m.set_attr(n, v as i32, &[vals[v.min(3)]]).unwrap();
        }
    }
    m
}

#[test]
fn fur_matches_js() {
    let d = data();
    for (name, c) in d["fur"].as_object().unwrap() {
        let rest = mesh_of(c["mesh"].as_str().unwrap(), &c["maps"], false);
        let shown_mesh = c["shown"].as_bool().unwrap().then(|| mesh_of(c["mesh"].as_str().unwrap(), &c["maps"], true));
        let g = match &shown_mesh {
            Some(s) => grow_fur(&c["rec"], Some(&rest), s),
            None => grow_fur(&c["rec"], Some(&rest), &rest),
        };
        let o = &c["out"];
        assert_eq!(g.n as f64, f(&o["n"]), "{name} n");
        assert_eq!(g.segs as f64, f(&o["segs"]), "{name} segs");
        assert!(near(g.wanted, f(&o["wanted"]), 1e-9), "{name} wanted");
        sum_check(&format!("{name} pts"), &f32s(&g.pts), &o["pts"], 2e-7);
        sum_check(&format!("{name} bases"), &f32s(&g.bases), &o["bases"], 2e-7);
        for (k, w) in o["radius"].as_array().unwrap().iter().enumerate() {
            assert!(near(f64::from(g.radius[k]), f(w), 1e-9), "{name} radius {k}");
        }
        match (&g.clumps, &o["clumps"]) {
            (Some(cl), w) if !w.is_null() => sum_check(&format!("{name} clumps"), &i2f(cl), w, 1e-9),
            (None, w) => assert!(w.is_null(), "{name} clumps"),
            _ => panic!("{name} clumps presence"),
        }
        if g.n > 0 {
            sum_check(&format!("{name} seg"), &f32s(&strand_segments(&g)), &c["seg"], 2e-7);
            let col = c["rec"]["colour"].as_str().unwrap_or("#8a5a34");
            let tip = c["rec"]["tip"].as_str().unwrap_or(col);
            let ln = strand_lines(&g, col, tip);
            sum_check(&format!("{name} lines pos"), &f32s(&ln.position), &c["lines"]["position"], 2e-7);
            sum_check(&format!("{name} lines col"), &f32s(&ln.color), &c["lines"]["color"], 2e-6);
            let rb = strand_ribbons(&g);
            sum_check(&format!("{name} rib pos"), &f32s(&rb.position), &c["ribbons"]["position"], 2e-7);
            sum_check(&format!("{name} rib nor"), &f32s(&rb.normal), &c["ribbons"]["normal"], 2e-6);
            let cd = fur_cards(&g, &c["rec"]).unwrap();
            arrays_check(&format!("{name} cards"), &cd.arrays, &c["cards"]);
            assert_eq!(cd.cards as f64, f(&c["cards"]["cards"]), "{name} cards count");
        }
    }
}

#[test]
fn fur_recipes_match_js() {
    let d = data();
    for c in d["furClean"].as_array().unwrap() {
        match clean_fur(&c["in"]) {
            Some(x) => assert!(jeq(&x.to_json(), &c["out"]), "{} vs {}", x.to_json(), c["out"]),
            None => assert!(c["out"].is_null()),
        }
    }
    for c in d["newFur"].as_array().unwrap() {
        let a = if c["a"].as_str() == Some("nan") { f64::NAN } else { f(&c["a"]) };
        let j = new_fur(a, f(&c["s"])).to_json();
        for k in ["seed", "density", "length", "radius", "segments", "curl", "turns", "clump", "frizz", "colour", "tip"] {
            assert!(jeq(&j[k], &c["out"][k]), "newFur {k}: {} vs {}", j[k], c["out"][k]);
        }
    }
    let mut gl: Vec<Guide> = vec![];
    for c in d["addGuide"].as_array().unwrap() {
        let v3 = |k: &str| {
            let a = c[k].as_array().unwrap();
            [f(&a[0]), f(&a[1]), f(&a[2])]
        };
        gl = add_guide(&gl, v3("p"), v3("d"), f(&c["r"]));
        let want = c["out"].as_array().unwrap();
        assert_eq!(gl.len(), want.len());
        for (g, w) in gl.iter().zip(want) {
            assert!(jeq(&serde_json::json!({"p": g.p, "d": g.d, "r": g.r}), w), "guide {g:?} vs {w}");
        }
    }
    let mut big: Vec<Guide> = vec![];
    for i in 0..650 {
        big = add_guide(&big, [f64::from(i), 0.0, 0.0], [0.0, 1.0, 0.0], 0.1);
    }
    let w = &d["addGuideBig"];
    assert_eq!(big.len() as f64, f(&w["n"]));
    assert_eq!(big[0].p[0], f(&w["first"]["p"][0]));
    assert_eq!(big[big.len() - 1].p[0], f(&w["last"]["p"][0]));
}

#[test]
fn hit_to_rest_band_match_js() {
    let d = data();
    let r = mesh_of("cube", &serde_json::json!([]), false);
    let s = mesh_of("cube", &serde_json::json!([]), true);
    let (t, ts) = (r.triangulate(false), s.triangulate(false));
    for c in d["hit"].as_array().unwrap() {
        let v3 = |k: &str| {
            let a = c[k].as_array().unwrap();
            [f(&a[0]), f(&a[1]), f(&a[2])]
        };
        for (m, tt, key) in [(&r, &t, "hit"), (&s, &ts, "hitS")] {
            let h = hit_mesh(m, tt, v3("o"), v3("d"));
            match (&h, &c[key]) {
                (Some(h), w) if !w.is_null() => {
                    assert_eq!(h.tri as f64, f(&w["tri"]), "tri");
                    assert!(near(h.t, f(&w["t"]), 1e-9), "t");
                    for k in 0..3 {
                        assert!(near(h.w[k], f(&w["w"][k]), 1e-9) && near(h.p[k], f(&w["p"][k]), 1e-9), "hit {k}");
                    }
                }
                (None, w) => assert!(w.is_null(), "expected a hit {w}"),
                _ => panic!("hit presence {key} {:?} {}", h, c[key]),
            }
        }
    }
    for c in d["toRest"].as_array().unwrap() {
        let q = to_rest(&r, &s, &ts, f(&c["tri"]) as usize, [0.3, -0.5, 0.8]);
        for k in 0..3 {
            assert!(near(q[k], f(&c["out"][k]), 1e-9), "toRest {k}");
        }
    }
    for c in d["band"].as_array().unwrap() {
        let want: Vec<&str> = c["out"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        assert_eq!(band_colours(c["a"].as_str().unwrap(), c["b"].as_str().unwrap(), f(&c["n"]) as usize), want);
    }
    let cube = mesh_of("cube", &serde_json::json!([]), false);
    let g = fur_of(Some(&d["fur"]["cube_comb"]["rec"]), Some(&cube), None);
    assert!(g.is_some());
    assert!(fur_of(None, Some(&cube), None).is_none());
}
