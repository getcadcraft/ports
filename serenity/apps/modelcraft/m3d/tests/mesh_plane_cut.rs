//! mesh/plane-cut.js (planeStatus, planeCut, planeCutBoth, planeSection) against the JS run under node. Oracle data: tests/data/mesh_plane_cut_oracle.json, made with
//! `MC_APP=<ModelCraft 0.17.0 app folder> node o_pcut.mjs mesh_plane_cut_oracle.json` (o_pcut.mjs imports mesh.js and mesh/plane-cut.js of ModelCraft 0.17.0, builds
//! cubes, a frame with a hole through it, an L-shaped prism, a tetrahedron and an open grid, with and without corner, vertex and edge attributes, materials, sharp
//! and seam edges, dead faces and loose points, cuts them by planes of every kind, keeping A or B, with and without a cap and on selected faces, and writes
//! the result's `toArrays` in full).

use cc_m3d::mesh_plane_cut::{CutResult, Plane, plane_cut, plane_cut_both, plane_section, plane_status};
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh, MeshArrays};
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
/// JS keeps attribute values in a Float32Array: the Rust layers hold f64, so the inputs are rounded the same way and the results compared to f32 precision.
fn f32r(x: f64) -> f64 {
    f64::from(x as f32)
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn ints(v: &Value) -> Vec<i32> {
    nums(v).iter().map(|x| *x as i32).collect()
}
fn p3(v: &Value) -> [f64; 3] {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
fn domain(s: &str) -> Domain {
    match s {
        "vertex" => Domain::Vertex,
        "corner" => Domain::Corner,
        "edge" => Domain::Edge,
        _ => Domain::Face,
    }
}

fn make(spec: &Value, o: &Value) -> Mesh {
    let pts: Vec<[f64; 3]> = spec["pts"].as_array().cloned().unwrap_or_default().iter().map(p3).collect();
    let faces: Vec<Vec<i32>> = spec["faces"].as_array().cloned().unwrap_or_default().iter().map(ints).collect();
    let mut m = Mesh::from_lists(&pts, &faces).expect("lists");
    // 0.17 `bulk` leaves a face with no paint (-1: MW.1787); the Rust `bulk` still gives 0 (the 0.16 behaviour mesh_bake pins), so say it here
    for f in 0..faces.len() as i32 {
        m.set_face_mat(f, -1);
    }
    if o["uv"].is_number() {
        m.add_attr("uv", Domain::Corner, 2, AttrType::F32, 0.0).expect("uv");
        for h in 0..m.nh as i32 {
            m.set_attr("uv", h, &[f32r(f64::from(h % 7) / 7.0), f32r(f64::from(h % 5) / 5.0)]).expect("uv");
        }
    }
    if o["color"].is_number() {
        m.add_attr("color", Domain::Vertex, 4, AttrType::F32, 1.0).expect("color");
        for v in 0..m.nv as i32 {
            m.set_attr("color", v, &[f32r(f64::from(v) / 10.0), 0.5, f32r(1.0 - f64::from(v) / 20.0), 1.0]).expect("color");
        }
    }
    if o["edge"].is_number() {
        m.add_attr("ew", Domain::Edge, 1, AttrType::F32, 0.0).expect("ew");
        for h in 0..m.nh as i32 {
            m.set_attr("ew", h, &[f64::from(h % 4) * 0.25]).expect("ew");
        }
    }
    if o["normal"].is_number() {
        m.add_attr("normal", Domain::Corner, 3, AttrType::F32, 0.0).expect("normal");
        for h in 0..m.nh as i32 {
            m.set_attr("normal", h, &[0.0, 0.0, 1.0]).expect("normal");
        }
    }
    if o["mats"].is_number() {
        for f in 0..faces.len() as i32 {
            let i = m.paint_index(["red", "blue"][(f % 2) as usize]).expect("paint");
            m.set_face_mat(f, i);
        }
    }
    for (key, flag) in [("sharp", 8u8), ("seam", 16u8)] {
        for fk in o[key].as_array().cloned().unwrap_or_default() {
            let n = ints(&fk);
            let h = m.face_corners(n[0])[n[1] as usize];
            m.set_edge_flag(h, flag, true);
        }
    }
    if let Some(d) = o["dead"].as_array() {
        let d: Vec<i32> = d.iter().map(|x| x.as_i64().unwrap_or(0) as i32).collect();
        m.remove_faces(&d, false);
    }
    m
}

fn same_arrays(g: &MeshArrays, w: &Value, name: &str) {
    assert_eq!(g.nv as i64, w["nv"].as_i64().unwrap_or(-1), "{name}: nv");
    assert_eq!(g.nf as i64, w["nf"].as_i64().unwrap_or(-1), "{name}: nf");
    let fl = |a: &[f64], b: &Value, what: &str| {
        let b = nums(b);
        assert_eq!(a.len(), b.len(), "{name}: {what} length");
        for (x, y) in a.iter().zip(&b) {
            assert!(close(*x, *y), "{name}: {what} {x} {y}");
        }
    };
    fl(&g.p, &w["p"], "p");
    let it = |a: &[i32], b: &Value, what: &str| assert_eq!(a, ints(b).as_slice(), "{name}: {what}");
    it(&g.fc, &w["fc"], "fc");
    it(&g.fi, &w["fi"], "fi");
    it(&g.fm, &w["fm"], "fm");
    let by = |a: &[u8], b: &Value, what: &str| assert_eq!(a.iter().map(|x| i32::from(*x)).collect::<Vec<_>>(), ints(b), "{name}: {what}");
    by(&g.ff, &w["ff"], "ff");
    by(&g.vf, &w["vf"], "vf");
    by(&g.hf, &w["hf"], "hf");
    let wa = w["attrs"].as_array().cloned().unwrap_or_default();
    assert_eq!(g.attrs.len(), wa.len(), "{name}: attrs");
    for (x, y) in g.attrs.iter().zip(&wa) {
        assert_eq!(x.name, y["name"].as_str().unwrap_or(""), "{name}");
        assert_eq!(x.domain, domain(y["domain"].as_str().unwrap_or("")), "{name}");
        assert_eq!(x.size as i64, y["size"].as_i64().unwrap_or(-1), "{name}");
        assert_eq!(x.ty == AttrType::I32, y["type"].as_str() == Some("i32"), "{name}");
        let b = nums(&y["data"]);
        assert_eq!(x.data.len(), b.len(), "{name}: attr {} length", x.name);
        for (p, q) in x.data.iter().zip(&b) {
            assert!((p - q).abs() <= 1e-6 * (1.0 + q.abs()), "{name}: attr {} {p} {q}", x.name);
        }
    }
}
fn same_result(g: &CutResult, w: &Value, name: &str) {
    assert_eq!(g.status, w["status"].as_str().unwrap_or(""), "{name}");
    assert_eq!(g.keep, w["keep"].as_str().unwrap_or(""), "{name}");
    assert_eq!(g.cap_faces, ints(&w["capFaces"]), "{name}: capFaces");
    assert_eq!(g.kept, ints(&w["kept"]), "{name}: kept");
    assert_eq!(g.rim, ints(&w["rim"]), "{name}: rim");
    assert_eq!(
        (g.capped as i64, g.open as i64, g.removed as i64),
        (w["capped"].as_i64().unwrap_or(-1), w["open"].as_i64().unwrap_or(-1), w["removed"].as_i64().unwrap_or(-1)),
        "{name}: counts"
    );
}
fn status_of(s: &str) -> &'static str {
    match s {
        "ok" => "ok",
        "touch" => "touch",
        _ => "miss",
    }
}

#[test]
fn planes_cut_meshes_as_the_js_cuts_them() {
    let all: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/mesh_plane_cut_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(all.len(), 33);
    let (mut cuts, mut capped) = (0, 0);
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let plane = Plane { p: p3(&c["plane"]["p"]), n: p3(&c["plane"]["n"]) };
        let r = &c["results"];
        let faces_of = |a: &Value| -> Option<Vec<i32>> { if a["faces"].is_array() { Some(ints(&a["faces"])) } else { None } };
        if let Some(s) = r["status"].as_str() {
            let m = make(&c["spec"], &c["opts"]);
            assert_eq!(plane_status(&m, &plane, None), status_of(s), "{name}: status");
        }
        if r["cut"].is_object() {
            let a = &c["results"]["cut"];
            let mut m = make(&c["spec"], &c["opts"]);
            let (keep_b, cap, faces) = cut_args(name, "cut");
            let got = plane_cut(&mut m, &plane, keep_b, cap, faces.as_deref()).expect("cut");
            same_result(&got, &a["r"], name);
            same_arrays(&m.to_arrays(), &a["m"], &format!("{name} cut"));
            cuts += 1;
            capped += got.capped;
        }
        if r["both"].is_object() {
            let a = &r["both"];
            let mut m = make(&c["spec"], &c["opts"]);
            let (_, cap, faces) = cut_args(name, "both");
            let got = plane_cut_both(&mut m, &plane, cap, faces.as_deref()).expect("both");
            assert_eq!(got.status, a["status"].as_str().unwrap_or(""), "{name}");
            match (&got.a, &a["a"]) {
                (Some(g), w) if w.is_object() => same_result(g, w, name),
                (None, w) => assert!(w.is_null(), "{name}"),
                _ => panic!("{name}: a"),
            }
            match (&got.b, &a["b"]) {
                (Some(g), w) if w.is_object() => same_result(g, w, name),
                (None, w) => assert!(w.is_null(), "{name}"),
                _ => panic!("{name}: b"),
            }
            same_arrays(&m.to_arrays(), &a["m"], &format!("{name} both a"));
            match (&got.other, &a["other"]) {
                (Some(o), w) if w.is_object() => same_arrays(&o.to_arrays(), w, &format!("{name} both b")),
                (None, w) => assert!(w.is_null(), "{name}"),
                _ => panic!("{name}: other"),
            }
        }
        if r["section"].is_object() {
            let a = &r["section"];
            let m = make(&c["spec"], &c["opts"]);
            let (keep_b, _, faces) = cut_args(name, "section");
            let got = plane_section(&m, &plane, keep_b, faces.as_deref()).expect("section");
            assert_eq!(got.status, a["status"].as_str().unwrap_or(""), "{name}");
            match (&got.removed, &a["removed"]) {
                (Some(o), w) if w.is_object() => same_arrays(&o.to_arrays(), w, &format!("{name} section")),
                (None, w) => assert!(w.is_null(), "{name}"),
                _ => panic!("{name}: removed"),
            }
            same_arrays(&m.to_arrays(), &a["m"], &format!("{name} section source"));
        }
        let _ = faces_of;
    }
    assert!(cuts >= 25 && capped >= 20, "{cuts} {capped}");
}

/// The options the oracle script gave each case (`keep`, `cap`, `faces`): the same table as in o_pcut.mjs.
fn cut_args(name: &str, op: &str) -> (bool, bool, Option<Vec<i32>>) {
    match (name, op) {
        ("cube mid, keep b, no cap", "cut") => (true, false, None),
        ("cube mid, keep b, no cap", "both") => (false, false, None),
        ("cube side faces only", "cut" | "both") => (false, true, Some(vec![2, 3])),
        ("cube side faces only", "section") => (false, true, Some(vec![2, 3, 4])),
        ("cube one face", "cut") => (true, true, Some(vec![1])),
        ("cube one face", "both") => (false, false, Some(vec![1, 5])),
        (_, "section") => (true, true, None),
        _ => (false, true, None),
    }
}
