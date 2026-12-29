//! boxlid-screw.js (0.17.0), the solids, against the JS: `node tests/boxlid_screw_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js >
//! tests/data/boxlid_screw_mesh_oracle.json`. The plug and socket (volume, triangle and vertex counts, bounds, area) and the grip outlines (their loops and
//! area), built by the JS on the real manifold-3d wasm; a refusal by its message key.

mod p1common;

use cc_manifold::{CrossSection, FillRule};
use cc_part::boxlid_parts::screw_dims;
use cc_part::boxlid_screw_mesh::{grip_outline, screw_plug, screw_socket};
use cc_part::jv;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/boxlid_screw_mesh_oracle.json");

fn pts(v: &Value) -> Vec<[f64; 2]> {
    jv::arr(Some(v)).iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect()
}

#[test]
fn boxlid_screw_mesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut solids, mut grips, mut refused) = (0, 0, 0);
    for c in jv::arr(root.get("calls")) {
        let want = &c["out"];
        match jv::s(c, "kind") {
            "plug" | "socket" => {
                let (ro, wall_t) = (jv::n(c, "ro"), jv::n(c, "wallT"));
                let res = jv::n(c, "res");
                let id = format!("{} {} ro {ro} wall {wall_t} res {res} {}", jv::s(c, "kind"), c["f"], c["opts"]);
                let Ok(d) = screw_dims(&c["f"], ro, wall_t, false) else {
                    bad.push(format!("{id}: Rust refused the sizes"));
                    continue;
                };
                solids += 1;
                if jv::s(c, "kind") == "plug" {
                    let m = screw_plug(&d, jv::n(&c["opts"], "z0"), res, jv::n(&c["opts"], "ext"));
                    same(want, &solid_summary(&m), &id, &mut bad);
                } else {
                    let s = screw_socket(&d, res);
                    let got = json!({"cut": s.cut.as_ref().map(solid_summary), "add": s.add.as_ref().map(solid_summary)});
                    same(want, &got, &id, &mut bad);
                }
            }
            _ => {
                let name = jv::s(c, "name");
                let id = format!("grip {name} {} keep {}", c["g"], c["keep"]);
                let outline = CrossSection::new(&[pts(&root["outlines"][name])], FillRule::Positive);
                match (grip_outline(&outline, &c["g"], jv::n(c, "keep")), want.get("threw")) {
                    (Ok(r), None) => {
                        grips += 1;
                        same(want, &json!({"polys": r.to_polygons(), "area": r.area()}), &id, &mut bad);
                    }
                    (Err(e), Some(w)) => {
                        refused += 1;
                        if w.as_str() != Some(e.as_str()) {
                            bad.push(format!("{id}: JS threw {w}, Rust {e}"));
                        }
                    }
                    (Ok(_), Some(w)) => bad.push(format!("{id}: JS threw {w}, Rust built it")),
                    (Err(e), None) => bad.push(format!("{id}: Rust refused with {e}, JS built it")),
                }
            }
        }
    }
    assert!(solids >= 40 && grips >= 60 && refused >= 15, "solids {solids}, grips {grips}, refused {refused}");
    report("boxlid-screw-mesh", &bad);
}
