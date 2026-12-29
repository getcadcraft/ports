// Oracle test for res_terrain_shape. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_e_oracle.json by:
//   node tests/fp21b4_e_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::jsv::{jnum, num};
use cc_bim::res_terrain_shape as t;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_e_oracle.json");

fn pt(v: &J) -> t::Pt {
    t::Pt { x: num(v.get("x")), y: num(v.get("y")), z: num(v.get("z")) }
}
fn pj(p: &t::Pt) -> J {
    json!({ "x": jnum(p.x), "y": jnum(p.y), "z": jnum(p.z) })
}
fn faces(v: &J) -> Vec<t::Face> {
    v.as_array()
        .map(|a| a.iter().map(|f| [num(f.get(0)) as usize, num(f.get(1)) as usize, num(f.get(2)) as usize]).collect())
        .unwrap_or_default()
}
fn fj(f: &[t::Face]) -> J {
    J::Array(f.iter().map(|x| json!([x[0], x[1], x[2]])).collect())
}
fn nums(v: &J) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| num(Some(x))).collect()).unwrap_or_default()
}

fn run_with(meshes: &[J], f: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    let mesh = |i: usize| -> (Vec<t::Pt>, Vec<t::Face>) {
        let m = &meshes[num(a.get(i)) as usize];
        (m["pts"].as_array().map(|p| p.iter().map(pt).collect()).unwrap_or_default(), faces(&m["faces"]))
    };
    Some(match f {
        "ringProblem" => {
            let ring: Vec<[f64; 2]> =
                arg(0).as_array().map(|r| r.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default();
            t::ring_problem(&ring).map_or(J::Null, |s| json!(s))
        }
        "addPoint" => {
            let (mut pts, fc) = mesh(0);
            let r = t::add_point(&mut pts, &fc, pt(&arg(1)));
            json!({ "res": r.map(|(f, i)| json!({ "faces": fj(&f), "i": i })), "n": pts.len(), "last": pts.last().map(pj) })
        }
        "removePoint" => {
            let (pts, fc) = mesh(0);
            let r = t::remove_point(&pts, &fc, num(a.get(1)) as usize);
            json!({ "res": r.map(|f| json!({ "faces": fj(&f) })), "n": pts.len(), "last": pts.last().map(pj) })
        }
        "movePoint" => {
            let (mut pts, fc) = mesh(0);
            let r = t::move_point(&mut pts, &fc, num(a.get(1)) as usize, pt(&arg(2)));
            json!({ "res": r.map(|(f, i)| json!({ "faces": fj(&f), "i": i })), "n": pts.len(), "last": pts.last().map(pj) })
        }
        "layerSolids" => {
            let (pts, fc) = mesh(0);
            let g0 = nums(&arg(1));
            let base: Vec<f64> = pts.iter().map(|_| -900.0).collect();
            let s = t::layer_solids(&pts, &fc, &g0, &base, &nums(&arg(2)));
            J::Array(
                s.iter()
                    .map(|x| json!({ "coords": x.coords.iter().map(|c| json!([jnum(c[0]), jnum(c[1]), jnum(c[2])])).collect::<Vec<_>>(), "tris": fj(&x.tris), "volume": jnum(x.volume) }))
                    .collect(),
            )
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let doc: J = serde_json::from_str(DOC).unwrap_or(J::Null);
    let meshes: Vec<J> = doc["meshes"].as_array().cloned().unwrap_or_default();
    let bad = fp19f_common::check(DOC, &|f, a| run_with(&meshes, f, a));
    assert!(
        bad.is_empty(),
        "{} of the cases differ:\n{}",
        bad.len(),
        bad.iter().take(10).map(|s| s.chars().take(500).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
}
