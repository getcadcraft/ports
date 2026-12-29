// Oracle test for res_terrain_site. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_h_oracle.json by:
//   node tests/fp21b4_h_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::jsv::{jnum, num, sval, truthy};
use cc_bim::res_terrain_shape::Pt;
use cc_bim::res_terrain_site as s;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_h_oracle.json");

fn pt(v: &J) -> Pt {
    Pt { x: num(v.get("x")), y: num(v.get("y")), z: num(v.get("z")) }
}
fn pairs(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default()
}

fn run(f: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match f {
        "hexToRgb" => {
            let v = arg(0);
            let text = if truthy(Some(&v)) { sval(Some(&v)) } else { String::new() };
            s::hex_to_rgb(&text).map_or(J::Null, |c| json!([jnum(c[0]), jnum(c[1]), jnum(c[2])]))
        }
        "packPoints" => J::String(s::pack_points(&pairs(&arg(0)), num(a.get(1)))),
        "rgQuantities" => {
            let found: Vec<(String, f64)> =
                arg(0).as_array().map(|l| l.iter().map(|q| (sval(q.get("Name")), num(q.get("v")))).collect()).unwrap_or_default();
            let r = s::rg_quantities(&found, &pairs(&arg(1)), num(a.get(2)));
            json!({ "area": jnum(r.area), "area3d": r.area3d.map(jnum), "volume": jnum(r.volume) })
        }
        "uppermost" => {
            let tris: Vec<s::Tri> = arg(0)
                .as_array()
                .map(|l| {
                    l.iter().map(|t| s::Tri { p: [pt(&t["p"][0]), pt(&t["p"][1]), pt(&t["p"][2])], up: t["up"] == J::Bool(true) }).collect()
                })
                .unwrap_or_default();
            J::Array(
                s::uppermost(&tris)
                    .iter()
                    .map(|t| json!({ "p": t.p.iter().map(|q| json!({ "x": jnum(q.x), "y": jnum(q.y), "z": jnum(q.z) })).collect::<Vec<_>>(), "up": t.up }))
                    .collect(),
            )
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(
        bad.is_empty(),
        "{} of the cases differ:\n{}",
        bad.len(),
        bad.iter().take(10).map(|s| s.chars().take(500).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
}
