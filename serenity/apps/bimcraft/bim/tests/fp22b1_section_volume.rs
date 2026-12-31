//! section-volume.js (section_volume.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/section_volume_oracle.json by:
//!   node tests/oracle_js/section_volume.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::section_volume::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

const INF: f64 = f64::INFINITY;

fn nums(v: &J) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap_or(INF)).collect()
}
fn v3(v: &J) -> [f64; 3] {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
/// A size in the oracle file: null is Infinity or NaN (both mean "no size" to the JavaScript).
fn size_of(v: &J) -> Option<[f64; 3]> {
    if v.is_null() { None } else { Some(v3(v)) }
}
fn raw_of(v: &J) -> J {
    if v == "__undef" { J::Null } else { v.clone() }
}
fn cell_json(c: &Cell) -> J {
    let mut tilt = serde_json::Map::new();
    for (f, t) in &c.tilt {
        tilt.insert((*f).to_string(), json!(t));
    }
    json!({"box": {"min": c.b.min, "max": c.b.max}, "tilt": tilt,
           "planes": c.planes.iter().map(|p| json!({"az": p.az, "el": p.el, "off": p.off})).collect::<Vec<_>>()})
}
fn plane_json(p: &Plane) -> J {
    match (p.face, p.extra) {
        (Some(f), _) => json!({"n": p.n, "p": p.p, "face": f}),
        (_, Some(e)) => json!({"n": p.n, "p": p.p, "extra": e}),
        _ => J::Null,
    }
}
fn spec_json(s: &Spec) -> J {
    json!({"groups": s.groups, "clauses": s.clauses.iter().map(|c| c.iter().map(|l| if l.neg { json!({"g": l.g, "neg": true}) } else { json!({"g": l.g}) }).collect::<Vec<_>>()).collect::<Vec<_>>()})
}
fn groups_of(v: &J) -> Vec<Vec<usize>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|g| g.as_array().unwrap().iter().map(|i| usize::try_from(i.as_u64().unwrap()).unwrap()).collect())
        .collect()
}
fn box_of(v: &J) -> BoxM {
    BoxM { min: v3(&v["min"]), max: v3(&v["max"]) }
}
fn cell_of(v: &J) -> Cell {
    clean_cell(v, [INF; 3])
}

#[test]
fn clean_cells_and_volumes() {
    let d = load("section_volume_oracle.json");
    let mut tilted = 0;
    for c in d["clean"].as_array().unwrap() {
        let size = size_of(&c["size"]).unwrap_or([INF; 3]);
        let cell = clean_cell(&raw_of(&c["raw"]), size);
        tilted += usize::from(!cell.tilt.is_empty());
        close(&cell_json(&cell), &c["out"], &format!("cleanCell {} {}", c["raw"], c["size"]));
        assert_eq!(is_plain_box(&cell), c["plain"].as_bool().unwrap());
    }
    assert!(tilted > 5);
    for c in d["volume"].as_array().unwrap() {
        let got: Vec<J> = clean_volume(&raw_of(&c["raw"]), size_of(&c["size"])).iter().map(cell_json).collect();
        close(&J::Array(got), &c["out"], &format!("cleanVolume {} {}", c["raw"], c["size"]));
    }
}

#[test]
fn planes_polyhedra_and_points() {
    let d = load("section_volume_oracle.json");
    for (i, c) in d["planes"].as_array().unwrap().iter().enumerate() {
        let cell = cell_of(&c["cell"]);
        let pl = cell_planes(&cell);
        close(&J::Array(pl.iter().map(plane_json).collect()), &c["out"], &format!("cellPlanes {i}"));
        close(&json!(centre_of(&cell.b)), &c["centre"], "centreOf");
        let p = &d["poly"][i];
        let h = polyhedron(&pl);
        close(&json!({"verts": h.verts, "loops": h.loops, "edges": h.edges}), &p["out"], &format!("polyhedron {i}"));
        let first = cell_planes(&cell_of(&d["planes"][0]["cell"]));
        let pts: Vec<[f64; 3]> =
            vec![[0., 0., 0.], [1., 1., 1.], [5., 5., 5.], [10., 10., 10.], [-1., 5., 5.], [2.5, 2.5, 2.5], [9.99, 0.01, 5.], [3., 3., 3.]];
        for (k, q) in pts.iter().enumerate() {
            let want = &d["inside"][i]["r"][k];
            let got = json!([
                inside(&pl, *q, 1e-6),
                inside(&pl, *q, 0.5),
                inside_any(&[pl.clone(), first.clone()], *q, 1e-6),
                inside_any(&[], *q, 1e-6)
            ]);
            assert_eq!(&got, want, "inside {i} {q:?}");
        }
    }
    for c in d["from"].as_array().unwrap() {
        let i = &c["in"];
        let e = plane_from_point(v3(&i[0]), v3(&i[1]), &box_of(&i[2]));
        close(&json!({"az": e.az, "el": e.el, "off": e.off}), &c["out"], &format!("planeFromPoint {i}"));
    }
}

#[test]
fn grips_specs_and_drags() {
    let d = load("section_volume_oracle.json");
    for c in d["grips"].as_array().unwrap() {
        let g: Vec<J> = box_grips(&box_of(&c["box"]))
            .iter()
            .map(|g| json!({"id": g.id, "kind": g.kind, "p": g.p, "faces": g.faces.iter().map(|f| json!([f.0, f.1])).collect::<Vec<_>>(), "axes": g.axes}))
            .collect();
        close(&J::Array(g), &c["out"], "boxGrips");
    }
    for c in d["specs"].as_array().unwrap() {
        if c["g"] == "none" {
            assert_eq!(spec_key(None), c["key"].as_str().unwrap());
            assert_eq!(spec_key(None), c["keyU"].as_str().unwrap());
            let s = Spec { groups: vec![vec![]], clauses: vec![vec![]] };
            assert_eq!(clip_glsl(&s), c["glsl"].as_str().unwrap());
            continue;
        }
        let g = groups_of(&c["g"]);
        let m = model_spec(&g);
        close(&spec_json(&m), &c["model"], "modelSpec");
        assert_eq!(spec_key(Some(&m)), c["key"].as_str().unwrap());
        assert_eq!(clip_glsl(&m), c["glsl"].as_str().unwrap());
        for cap in c["caps"].as_array().unwrap() {
            let (ci, ii) = (usize::try_from(cap["c"].as_u64().unwrap()).unwrap(), usize::try_from(cap["i"].as_u64().unwrap()).unwrap());
            let (order, spec) = cap_spec(&g, ci, ii).unwrap();
            close(&json!({"order": order, "spec": spec_json(&spec)}), &cap["out"], "capSpec");
            assert_eq!(spec_key(Some(&spec)), cap["key"].as_str().unwrap());
            assert_eq!(clip_glsl(&spec), cap["glsl"].as_str().unwrap());
        }
        assert!(cap_spec(&g, g.len(), 0).is_none());
    }
    let mut hit = 0;
    for c in d["drag"].as_array().unwrap() {
        let axes: Vec<usize> = c["axes"].as_array().unwrap().iter().map(|a| usize::try_from(a.as_u64().unwrap()).unwrap()).collect();
        let got = drag_delta(v3(&c["ray"]["o"]), v3(&c["ray"]["d"]), v3(&c["start"]), &axes, v3(&c["view"]));
        hit += usize::from(got.is_some());
        close(&got.map_or(J::Null, |v| json!(v)), &c["out"], &format!("dragDelta {c}"));
    }
    assert!(hit > 20);
    for c in d["dragBox"].as_array().unwrap() {
        let faces: Vec<(usize, u8)> = c["faces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| (usize::try_from(f[0].as_u64().unwrap()).unwrap(), u8::try_from(f[1].as_u64().unwrap()).unwrap()))
            .collect();
        let size = size_of(&c["size"]).unwrap_or([INF; 3]);
        for (key, ms) in [("out", 0.01), ("out2", 1.0)] {
            let b = drag_box(&box_of(&c["box"]), &faces, v3(&c["delta"]), size, ms);
            close(&json!({"min": b.min, "max": b.max}), &c[key], &format!("dragBox {c}"));
        }
    }
}
