//! outside-shell.js and the rest of workplane/plane.js (BimCraft 0.17.0) against the JavaScript. Expected values are recorded by the
//! Node oracle in data/fp22_b2_shell_oracle.json:
//!   node tests/fp22_b2_shell_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::draw::model_workplane::Frame;
use cc_bim::jsv::{jnum, num};
use cc_bim::outside_shell as os;
use cc_bim::workplane_plane as wp;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b2_shell_oracle.json");

fn v3(v: &J) -> [f64; 3] {
    [num(v.get(0)), num(v.get(1)), num(v.get(2))]
}
fn v2(v: &J) -> [f64; 2] {
    [num(v.get(0)), num(v.get(1))]
}
fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(v2).collect()).unwrap_or_default()
}
fn frame(v: &J) -> Frame {
    Frame { o: v3(&v["o"]), x: v3(&v["x"]), y: v3(&v["y"]), n: v3(&v["n"]) }
}
fn storeys(v: &J) -> Vec<os::Storey> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|s| os::Storey {
                    loops: s["loops"].as_array().map(|l| l.iter().map(pts).collect()).unwrap_or_default(),
                    holes: s["holes"].as_array().map(|l| l.iter().map(pts).collect()).unwrap_or_default(),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default()
}
fn polys(v: &J) -> Vec<os::Poly> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| os::Poly {
                    outer: pts(&p["outer"]),
                    holes: p["holes"].as_array().map(|l| l.iter().map(pts).collect()).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}
fn frame_j(f: &Frame) -> J {
    f.to_json()
}
fn poly_j(p: &[[f64; 2]]) -> J {
    J::Array(p.iter().map(|q| json!([jnum(q[0]), jnum(q[1])])).collect())
}

fn run(f: &str, a: &[J], _doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    Some(Ok(match f {
        "linePlane" => wp::line_plane(v2(&a0), v2(&a1), if a2.is_null() { 0.0 } else { num(Some(&a2)) }).map_or(J::Null, |x| frame_j(&x)),
        "acrossPlane" => wp::across_plane(&frame(&a0), v2(&a1), v2(&a2)).map_or(J::Null, |x| frame_j(&x)),
        "isLevel" => J::Bool(wp::is_level(&frame(&a0))),
        "polyArea" => jnum(wp::poly_area(&pts(&a0))),
        "insetConvex" => wp::inset_convex(&pts(&a0), num(Some(&a1))).map_or(J::Null, |x| poly_j(&x)),
        "clipConvex" => poly_j(&wp::clip_convex(&pts(&a0), &pts(&a1))),
        "faceOutline" => {
            let tris: Vec<f64> = a1.as_array().map(|t| t.iter().map(|x| num(Some(x))).collect()).unwrap_or_default();
            let tol = if a2.is_null() { 0.5 } else { num(Some(&a2)) };
            wp::face_outline(&frame(&a0), &tris, tol)
                .map_or(J::Null, |o| json!({ "outline": poly_j(&o.outline), "area": jnum(o.area), "holes": o.holes }))
        }
        "meantByName" => {
            let t: Vec<String> = a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
            J::Bool(os::meant_by_name(&t.iter().map(String::as_str).collect::<Vec<_>>()))
        }
        "inRing" => J::Bool(os::in_ring(v2(&a0), &pts(&a1))),
        "outsidePart" => {
            let st = storeys(&a1);
            let region = os::Region::new(st.iter().collect());
            let r = os::outside_part(&polys(&a0), &region);
            json!({ "area": jnum(r.area), "total": jnum(r.total), "reach": jnum(r.reach), "at": r.at.map_or(J::Null, |p| json!([jnum(p[0]), jnum(p[1])])) })
        }
        "outsideLength" => {
            let st = storeys(&a1);
            jnum(os::outside_length(&pts(&a0), &os::Region::new(st.iter().collect())))
        }
        "roofZ" => {
            let tris: Vec<[f64; 9]> = a0
                .as_array()
                .map(|t| {
                    t.iter()
                        .map(|x| {
                            let mut o = [0.0; 9];
                            for (i, s) in o.iter_mut().enumerate() {
                                *s = num(x.get(i));
                            }
                            o
                        })
                        .collect()
                })
                .unwrap_or_default();
            os::roof_z(&tris, v2(&a1)).map_or(J::Null, jnum)
        }
        "outsideShell" => os::outside_shell(&a0, if a1.is_null() { 20.0 } else { num(Some(&a1)) }, None),
        _ => return None,
    }))
}

#[test]
fn outside_shell_and_plane_match_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 480, &run);
    assert!(bad.is_empty(), "{} failures, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
