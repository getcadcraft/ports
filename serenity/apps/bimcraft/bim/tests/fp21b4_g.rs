// Oracle test for res_terrain_cut. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_g_oracle.json by:
//   node tests/fp21b4_g_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::jsv::{jnum, num};
use cc_bim::res_terrain_cut as c;
use cc_bim::res_terrain_shape::{Face, Pt};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_g_oracle.json");

fn nums(v: &J) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| num(Some(x))).collect()).unwrap_or_default()
}

fn run_with(meshes: &[J], f: &str, a: &[J]) -> Option<J> {
    if f != "cutGround" {
        return None;
    }
    let m = &meshes[num(a.first()) as usize];
    let ground = c::Ground {
        pts: m["pts"]
            .as_array()
            .map(|p| p.iter().map(|v| Pt { x: num(v.get("x")), y: num(v.get("y")), z: num(v.get("z")) }).collect())
            .unwrap_or_default(),
        faces: m["faces"]
            .as_array()
            .map(|a| a.iter().map(|f| [num(f.get(0)) as usize, num(f.get(1)) as usize, num(f.get(2)) as usize] as Face).collect())
            .unwrap_or_default(),
        g0: nums(&m["g0"]),
        base: nums(&m["base"]),
    };
    let regions: Vec<c::Cut> = a
        .get(2)
        .and_then(J::as_array)
        .map(|r| {
            r.iter()
                .map(|x| c::Cut {
                    points: x["points"].as_array().map(|p| p.iter().map(|q| [num(q.get(0)), num(q.get(1))]).collect()).unwrap_or_default(),
                    cut: num(x.get("cut")),
                })
                .collect()
        })
        .unwrap_or_default();
    let r = c::cut_ground(&ground, &regions);
    Some(json!({
        "pts": r.pts.iter().map(|p| json!({ "x": jnum(p.x), "y": jnum(p.y), "z": jnum(p.z) })).collect::<Vec<_>>(),
        "faces": r.faces.iter().map(|f| json!([f[0], f[1], f[2]])).collect::<Vec<_>>(),
        "g0": r.g0.iter().map(|v| jnum(*v)).collect::<Vec<_>>(),
        "base": r.base.iter().map(|v| jnum(*v)).collect::<Vec<_>>(),
    }))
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
