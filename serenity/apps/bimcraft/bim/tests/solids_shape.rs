//! solids-shape.js 0.17.0 (draw/solids_shape.rs): outlineRing, outlineProblem, offsetRing, maxTaper, extrudeMesh, meshVolume, ringArea, axisSide and
//! turnVolume on rectangles, an L, concave and arc outlines, against the JavaScript. Expected values come from the JavaScript in
//! data/solids_shape_oracle.json:
//!   node tests/solids_shape_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::solids_shape as ss;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn n(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn outline(v: &J) -> Vec<ss::Pt> {
    v.as_array().unwrap().iter().map(|p| [n(&p[0]), n(&p[1]), p.get(2).map_or(0.0, n)]).collect()
}
fn ring(v: &J) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [n(&p[0]), n(&p[1])]).collect()
}
fn rj(r: &[[f64; 2]]) -> J {
    json!(r.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>())
}
fn mj(m: &ss::SolidMesh) -> J {
    json!({ "positions": m.positions, "indices": m.indices })
}
fn axis(v: &J) -> Option<[f64; 4]> {
    v.as_array().map(|a| [n(&a[0]), n(&a[1]), n(&a[2]), n(&a[3])])
}

#[test]
fn solids_shape_matches_the_javascript() {
    let d = load("solids_shape_oracle.json");
    let c = &d["cases"];
    for x in c["ring"].as_array().unwrap() {
        let got = rj(&ss::outline_ring(&outline(&x["outline"])));
        close(&got, &x["out"]["ok"], &format!("ring {}", x["k"]));
    }
    for x in c["problem"].as_array().unwrap() {
        let o = outline(&d["outlines"][x["k"].as_str().unwrap()]);
        close(&json!(ss::outline_problem(&o)), &x["out"]["ok"], &format!("problem {}", x["k"]));
    }
    let rings = |k: &J| -> Vec<[f64; 2]> { ring(&c["ring"].as_array().unwrap().iter().find(|r| r["k"] == *k).unwrap()["out"]["ok"]) };
    for x in c["offset"].as_array().unwrap() {
        let got = ss::offset_ring(&rings(&x["k"]), n(&x["d"])).map_or(J::Null, |r| rj(&r));
        close(&got, &x["out"]["ok"], &format!("offset {} {}", x["k"], x["d"]));
    }
    for x in c["taper"].as_array().unwrap() {
        close(&json!(ss::max_taper(&rings(&x["k"]), n(&x["reach"]))), &x["out"]["ok"], &format!("taper {} {}", x["k"], x["reach"]));
    }
    for x in c["extrude"].as_array().unwrap() {
        let m = ss::extrude_mesh(&rings(&x["k"]), n(&x["d1"]), n(&x["d2"]), n(&x["taper"]));
        let name = format!("extrude {} {} {} {}", x["k"], x["d1"], x["d2"], x["taper"]);
        close(&m.as_ref().map_or(J::Null, mj), &x["out"]["ok"], &name);
        if let Some(m) = &m {
            close(&json!(ss::mesh_volume(m)), &x["vol"]["ok"], &format!("{name} volume"));
        }
    }
    for x in c["axis"].as_array().unwrap() {
        close(&json!(ss::axis_side(&rings(&x["k"]), axis(&x["axis"]))), &x["side"], &format!("axis {} {}", x["k"], x["axis"]));
    }
    for x in c["turn"].as_array().unwrap() {
        let a = axis(&x["axis"]).unwrap();
        close(&json!(ss::turn_volume(&rings(&x["k"]), a, n(&x["angle"]))), &x["out"]["ok"], &format!("turn {} {}", x["k"], x["axis"]));
    }
    for x in c["misc"].as_array().unwrap() {
        match x["k"].as_str().unwrap() {
            "circleOutline" => close(&json!(ss::circle_outline([1.0, 2.0], 3.0)), &x["out"], "circle"),
            "MAX_TAPER" => close(&json!(ss::MAX_TAPER), &x["out"], "max taper"),
            k => close(&json!(ss::ring_area(&rings(&x["k"]))), &x["area"], &format!("area {k}")),
        }
    }
}
