//! mass-cage.js (draw/mass_cage.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in data/fp19b1_b_oracle.json by:
//!   node tests/fp19b1_b_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::draw::mass_cage as mc;
use cc_bim::draw::mass_cage::{Cage, Mesh, V3};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19b1_b_oracle.json");

fn num(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &J) -> V3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn pts3(v: &J) -> Vec<V3> {
    v.as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default()
}
fn faces(v: &J) -> Vec<Vec<usize>> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|f| f.as_array().map(|l| l.iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect()).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default()
}
fn cage(v: &J) -> Cage {
    Cage {
        v: pts3(&v["v"]),
        f: faces(&v["f"]),
        crease: v["crease"].as_array().map(|a| a.iter().map(|e| [num(&e[0]), num(&e[1])]).collect()).unwrap_or_default(),
        corner: v["corner"].as_array().map(|a| a.iter().map(num).collect()).unwrap_or_default(),
        level: v["level"].as_u64().unwrap_or(0) as u32,
        grounded: v["grounded"].as_bool().unwrap_or(false),
    }
}
fn p2(v: &J) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn ring(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(p2).collect()).unwrap_or_default()
}
/// the summary the oracle writes: counts, sums of the coordinates and of the weighted indices, first and last point and face
fn sum_of(v: &[V3], f: &[Vec<usize>], c: Option<&Cage>) -> J {
    let sv: Vec<f64> = (0..3).map(|k| v.iter().map(|p| p[k]).sum()).collect();
    let si: usize = f.iter().enumerate().map(|(i, fl)| fl.iter().enumerate().map(|(j, x)| x * (j + 1) * (i % 7 + 1)).sum::<usize>()).sum();
    json!({
        "nv": v.len(), "nf": f.len(), "sv": sv, "si": si, "v0": v.first(), "v1": v.last(), "f0": f.first(), "f1": f.last(),
        "nc": c.map_or(0, |c| c.crease.len()), "nk": c.map_or(0, |c| c.corner.len()),
        "lv": c.map(|c| c.level), "gr": c.map(|c| c.grounded),
    })
}
fn sum_mesh(m: &Mesh) -> J {
    let mut s = sum_of(&m.v, &m.f, None);
    s["lv"] = J::Null;
    s["gr"] = J::Null;
    s
}
fn sum_cage(c: &Cage) -> J {
    sum_of(&c.v, &c.f, Some(c))
}
fn tri_sum(t: &[mc::Tri]) -> f64 {
    t.iter().flat_map(|x| x.iter().flat_map(|p| p.iter())).sum()
}
fn res<T>(r: cc_bim::api::R<T>, f: impl FnOnce(T) -> J) -> J {
    match r {
        Ok(x) => json!({ "ok": f(x) }),
        Err(e) => json!({ "throws": if e.0.starts_with("TypeError") { "TypeError" } else { e.0.as_str() } }),
    }
}
fn solid(v: &J) -> mc::Solid {
    if v.get("cage").is_some() {
        return mc::Solid::Cage(cage(&v["cage"]));
    }
    let body = |b: &J| mc::Body { pts: ring(&b["pts"]), z0: if b["z0"].is_null() { f64::NAN } else { num(&b["z0"]) }, h: num(&b["h"]) };
    match v["bodies"].as_array() {
        Some(a) => mc::Solid::Bodies(a.iter().map(body).collect()),
        None => mc::Solid::Bodies(vec![body(v)]),
    }
}

fn run(f: &str, a: &[J]) -> Option<J> {
    let ok = |v: J| Some(json!({ "ok": v }));
    match f {
        "closedProblem" => ok(json!(mc::closed_problem(&cage(&a[0]).mesh()))),
        "areaVector" => ok(json!(mc::area_vector(&pts3(&a[0])))),
        "isFlat" => ok(json!(mc::is_flat(&pts3(&a[0]), a.get(1).map_or(0.5, num)))),
        "trisOf" => {
            let t = mc::tris_of(&cage(&a[0]).mesh());
            ok(json!({ "n": t.len(), "s": tri_sum(&t), "t0": t.first(), "t1": t.last() }))
        }
        "flatFaces" => {
            let t = mc::flat_faces(&cage(&a[0]).mesh());
            let s: f64 = t.iter().flat_map(|x| x.iter().flat_map(|p| p.iter())).sum();
            ok(json!({ "n": t.len(), "s": s, "len": t.iter().map(Vec::len).collect::<Vec<_>>() }))
        }
        "volumeOf" => ok(json!(mc::volume_of(&mc::tris_of(&cage(&a[0]).mesh())))),
        "sliceAt" => {
            let s = mc::slice_at(&cage(&a[0]).mesh(), num(&a[1]));
            ok(json!({ "area": s.area, "loops": s.loops }))
        }
        "limitOfCage" => Some(res(mc::limit_of_cage(&cage(&a[0])), |m| sum_mesh(&m))),
        "limitFaceCount" => {
            let c = cage(&a[0]);
            ok(json!(mc::limit_face_count(&c, c.level)))
        }
        "measureCage" => Some(res(mc::measure_cage(&cage(&a[0]), num(&a[1])), |m| {
            json!({ "footprint_m2": m.footprint_m2, "gross_m2": m.gross_m2, "volume_m3": m.volume_m3, "floors": m.floors, "envelope_m2": m.envelope_m2,
                    "floorAreas_m2": m.floor_areas_m2, "height": m.height, "base": m.base })
        })),
        "zRange" => {
            let (lo, hi) = mc::z_range(&cage(&a[0]).mesh());
            ok(json!([lo, hi]))
        }
        "checkCage" => Some(res(mc::check_cage(&cage(&a[0])), |()| json!(true))),
        "crossesItself" => ok(json!(mc::crosses_itself(&cage(&a[0]).mesh()))),
        "cageJSON" => ok(mc::cage_json(&cage(&a[0]))),
        "joinFaces" => ok(sum_cage(&mc::join_faces(&cage(&a[0])))),
        "ringArea2" => ok(json!(mc::ring_area2(&ring(&a[0])))),
        "straight" => ok(json!(mc::straight(&ring(&a[0])))),
        "readCage" => Some(match mc::read_cage(&a[0]) {
            Some(c) => {
                let mut s = sum_cage(&c);
                s["crease"] = json!(c.crease);
                s["corner"] = json!(c.corner);
                json!({ "ok": s })
            }
            None => json!({ "ok": null }),
        }),
        "cageOfSolid" => Some(res(mc::cage_of_solid(&solid(&a[0])), |c| {
            let mut s = sum_cage(&c);
            s["crease"] = json!(c.crease);
            s["corner"] = json!(c.corner);
            s
        })),
        _ => None,
    }
}

#[test]
fn mass_cage_matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
