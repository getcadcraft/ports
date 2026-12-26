//! Oracle from node with app/soft/{field,mesher,soft-mesh,soft-tool}.js at modelcraft-0.16.0:
//!   node soft_oracle.mjs > tests/data/soft_oracle.json   (soft-mc.js's `niceSize` is not exported; the script holds a
//!   verbatim copy). Arrays are compared by count, sum, an index-weighted sum and the first and last six values.
use cc_m3d::soft::*;
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/soft_oracle.json")).expect("oracle json")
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
fn jeq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => near(x.as_f64().unwrap(), y.as_f64().unwrap(), 1e-9),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| jeq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| jeq(v, w))),
        _ => a == b,
    }
}
fn soft_of(v: &Value) -> Soft {
    clean_soft(v).expect("clean soft")
}
fn p3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

#[test]
fn case_table_matches_js() {
    let want = data()["cases"].clone();
    let got = cases();
    assert_eq!(got.len(), 256);
    for (set, loops) in got.iter().enumerate() {
        let w = want[set].as_array().unwrap();
        assert_eq!(loops.len(), w.len(), "set {set} loops");
        for (l, wl) in loops.iter().zip(w) {
            let edges: Vec<f64> = wl["edges"].as_array().unwrap().iter().map(f).collect();
            assert_eq!(l.edges.iter().map(|e| *e as f64).collect::<Vec<_>>(), edges, "set {set} edges");
            assert_eq!(f64::from(l.apex), f(&wl["apex"]), "set {set} apex");
        }
    }
}

#[test]
fn skins_match_js() {
    for (name, c) in data()["mesh"].as_object().unwrap() {
        let s = soft_of(&c["in"]);
        match (bounds_of(&s), &c["bounds"]) {
            (Some((lo, hi)), w) if !w.is_null() => {
                for k in 0..3 {
                    assert!(near(lo[k], f(&w["min"][k]), 1e-9) && near(hi[k], f(&w["max"][k]), 1e-9), "{name} bounds");
                }
            }
            (None, w) => assert!(w.is_null(), "{name} bounds"),
            _ => panic!("{name} bounds presence"),
        }
        let fld = field_of(&s);
        for q in c["field"].as_array().unwrap() {
            let p = p3(&q[0]);
            assert!(near(fld.eval(p[0], p[1], p[2]), f(&q[1]), 1e-9), "{name} field at {p:?}");
        }
        let r = mesh_soft(&s, None);
        sum_check(&format!("{name} positions"), &r.positions, &c["positions"], 1e-9);
        let tri: Vec<f64> = r.triangles.iter().map(|x| f64::from(*x)).collect();
        sum_check(&format!("{name} triangles"), &tri, &c["triangles"], 1e-9);
        let nor: Vec<f64> = r.normals.iter().map(|x| f64::from(*x)).collect();
        sum_check(&format!("{name} normals"), &nor, &c["normals"], 2e-6);
        assert!(near(r.cell, f(&c["cell"]), 1e-9), "{name} cell");
        assert_eq!(r.samples as f64, f(&c["samples"]), "{name} samples");
        if !c["soft"].is_null() {
            let m = soft_mesh(&s, None, true);
            let w = &c["soft"];
            assert_eq!(m.nv as f64, f(&w["nv"]), "{name} nv");
            assert_eq!(m.face_count() as f64, f(&w["nf"]), "{name} nf");
            assert_eq!(m.nh as f64, f(&w["nh"]), "{name} nh");
            let na = m.attr_array("normal").unwrap();
            let mut ns = 0.0;
            for h in 0..m.nh {
                for k in 0..3 {
                    ns += na[h * 3 + k] * (1 + (h % 5)) as f64;
                }
            }
            assert!(near(ns, f(&w["ns"]), 2e-5), "{name} normal attr {ns} vs {}", w["ns"]);
            let m2 = mesh_of_skin(&r, false);
            assert_eq!(m2.has_attr("normal"), w["nofaceattr"].as_bool().unwrap());
            assert_eq!(m2.face_count() as f64, f(&w["nf2"]));
        }
    }
}

#[test]
fn fineness_matches_js() {
    let d = data();
    let s = soft_of(&data()["mesh"]["two"]["in"]);
    for c in d["fineness"].as_array().unwrap() {
        let r = mesh_soft(&s, Some(f(&c["fn"])));
        assert_eq!(r.triangles.len() as f64, f(&c["tri"]), "fineness {}", c["fn"]);
        assert_eq!(r.positions.len() as f64, f(&c["pos"]));
        assert!(near(r.cell, f(&c["cell"]), 1e-9));
    }
    let w = &d["softMeshF"];
    assert_eq!(soft_mesh(&s, Some(20.0), false).face_count() as f64, f(&w["f20"]));
    assert_eq!(soft_mesh(&s, Some(0.0), false).face_count() as f64, f(&w["f0"]));
    assert_eq!(soft_mesh(&s, None, false).face_count() as f64, f(&w["def"]));
}

#[test]
fn clean_and_helpers_match_js() {
    let d = data();
    for c in d["clean"].as_array().unwrap() {
        match clean_soft(&c["in"]) {
            Some(s) if c["out"].get("n").is_some() => {
                assert_eq!(s.shapes.len() as f64, f(&c["out"]["n"]));
                let ids: Vec<f64> = s.shapes.iter().take(8).map(|x| x.id as f64).collect();
                assert_eq!(ids, c["out"]["ids"].as_array().unwrap().iter().map(f).collect::<Vec<_>>());
                assert!(jeq(&s.shapes[s.shapes.len() - 1].to_json(), &c["out"]["last"]));
                assert!(near(s.blend, f(&c["out"]["blend"]), 1e-9) && near(s.fineness, f(&c["out"]["fineness"]), 1e-9));
            }
            Some(s) => assert!(jeq(&s.to_json(), &c["out"]), "{} vs {}", s.to_json(), c["out"]),
            None => assert!(c["out"].is_null(), "should clean to {}", c["out"]),
        }
    }
    for c in d["smooth"].as_array().unwrap() {
        assert!(near(smooth_min(f(&c["a"]), f(&c["b"]), f(&c["k"])), f(&c["min"]), 1e-12));
        assert!(near(smooth_max(f(&c["a"]), f(&c["b"]), f(&c["k"])), f(&c["max"]), 1e-12));
    }
    assert_eq!(next_id(&Soft { blend: 0.0, fineness: 64.0, shapes: vec![] }), 1);
    let ns: Vec<Shape> = ["ball", "capsule", "box"].iter().map(|t| new_shape(t, [1.0, 2.0, 3.0], 0.4, 7)).collect();
    for (s, w) in ns.iter().zip(d["newShape"].as_array().unwrap()) {
        let mut j = s.to_json();
        let o = j.as_object_mut().unwrap();
        if s.ty == "box" {
            // newShape's box carries rot [0,0,0] and the round as 0.15 of the size
            assert!(near(s.round, f(&w["round"]), 1e-12));
        }
        for (k, v) in w.as_object().unwrap() {
            assert!(o.get(k).is_some_and(|x| jeq(x, v)), "newShape {} key {k}: {:?} vs {v}", s.ty, o.get(k));
        }
    }
    for c in d["nice"].as_array().unwrap() {
        let x = if c["x"].as_str() == Some("nan") { f64::NAN } else { f(&c["x"]) };
        assert!(near(nice_size(x), f(&c["out"]), 1e-12), "niceSize {x}");
    }
}

fn shape_of(v: &Value) -> Shape {
    let mut s = soft_of(&serde_json::json!({"shapes": [v]})).shapes.remove(0);
    s.id = f(&v["id"]) as i64;
    s
}

#[test]
fn tool_maths_match_js() {
    let d = data();
    for c in d["wire"].as_array().unwrap() {
        let s = shape_of(&c["s"]);
        let mut w = vec![];
        shape_wire(&s, &mut w);
        sum_check("wire", &w, &c["wire"], 1e-9);
        let hs = handles_of(&s);
        let want = c["handles"].as_array().unwrap();
        assert_eq!(hs.len(), want.len());
        for (h, w) in hs.iter().zip(want) {
            assert_eq!(h.id as f64, f(&w["id"]));
            assert_eq!(h.which, w["which"].as_str().unwrap());
            let p = p3(&w["p"]);
            for k in 0..3 {
                assert!(near(h.p[k], p[k], 1e-9), "handle {k}");
            }
        }
    }
    for c in d["drag"].as_array().unwrap() {
        let s = shape_of(&c["s"]);
        let o = drag_shape(&s, c["w"].as_str().unwrap(), p3(&c["from"]), p3(&c["to"]));
        let j = o.to_json();
        for (k, v) in c["out"].as_object().unwrap() {
            assert!(j.get(k).is_some_and(|x| jeq(x, v)), "drag {} {}: {:?} vs {v}", c["s"]["type"], c["w"], j.get(k));
        }
    }
    let mut p = PickedShapes::default();
    p.pick_shape(4, 7);
    assert_eq!([p.picked_shape(4), p.picked_shape(5)], [7, 0]);
}
