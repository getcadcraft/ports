// Oracle test for res_terrain_pure (the plain-data parts of res-terrain.js): the expected values come from the JavaScript
// (node tests/fp19f2_h_oracle.mjs tests/data/fp19f2_h_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
// The JS makes note and surface-name texts with `t(key, vars)`; with no catalog loaded (as in the oracle) that is the key.
mod fp19f_common;
use cc_bim::jsv::{jnum, num};
use cc_bim::res_terrain_pure as rt;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_h_oracle.json");

fn arr(v: Option<&J>) -> &[J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}
fn nn(v: Option<&J>) -> f64 {
    match v {
        None | Some(J::Null) => f64::NAN,
        other => num(other),
    }
}
fn p3(p: &J) -> [f64; 3] {
    [nn(p.get("x")), nn(p.get("y")), nn(p.get("z"))]
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    Some(match name {
        "clampDetail" => jnum(rt::clamp_detail(num(a0))),
        "groundCell" => {
            let pts: Vec<(f64, f64)> = arr(a0).iter().map(|p| (nn(p.get("x")), nn(p.get("y")))).collect();
            let d = a.get(1).filter(|x| !x.is_null()).map_or(20000.0, |x| num(Some(x)));
            let u = a.get(2).filter(|x| !x.is_null()).map_or(1000.0, |x| num(Some(x)));
            let (m, cell) = rt::ground_cell(&pts, d, u);
            json!({ "m": jnum(m), "cell": jnum(cell) })
        }
        "thinReport" => {
            let all: Vec<[f64; 3]> = arr(a0).iter().map(p3).collect();
            let kept: Vec<(f64, f64)> = arr(a.get(1)).iter().map(|p| (nn(p.get("x")), nn(p.get("y")))).collect();
            let el = |x: f64, y: f64| if !(0.0..=500.0).contains(&x) { None } else { Some(0.01 * x + 0.02 * y) };
            rt::thin_report(&all, &kept, &el)
        }
        "shapedFaces" => rt::shaped_faces(a0?).unwrap_or(J::Null),
        "groundPoints" => rt::ground_points(a0?),
        "packEdits" => {
            let e: Vec<(f64, f64)> = arr(a0).iter().map(|p| (num(p.get(0)), num(p.get(1)))).collect();
            json!(rt::pack_edits(&e))
        }
        "packAdded" => json!(rt::pack_added(&arr(a0).iter().map(p3).collect::<Vec<_>>())),
        "groundEdgesIn" => {
            let poly: Vec<[f64; 2]> = arr(a.get(1)).iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect();
            let b = a.get(2).filter(|x| !x.is_null()).map(|b| [num(b.get(0)), num(b.get(1)), num(b.get(2)), num(b.get(3))]);
            rt::ground_edges_in(a0?, &poly, b)
        }
        "readLandXmlSurfaces" => match rt::read_land_xml_surfaces(a0?.as_str()?) {
            Ok(mut v) => {
                if let Some(ss) = v.get_mut("surfaces").and_then(J::as_array_mut) {
                    for s in ss {
                        if let Some(o) = s.as_object_mut() {
                            o.remove("nameVars");
                        }
                    }
                }
                if let Some(ns) = v.get_mut("notes").and_then(J::as_array_mut) {
                    for n in ns {
                        *n = n.get("key").cloned().unwrap_or(J::Null);
                    }
                }
                v
            }
            Err(e) => json!({ "$throws": true, "key": if e.starts_with("res.") { json!(e) } else { J::Null } }),
        },
        _ => return None,
    })
}

#[test]
fn fp19f2_h_res_terrain_pure() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
