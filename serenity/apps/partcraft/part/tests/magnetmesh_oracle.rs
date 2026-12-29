//! magnetmesh.js (0.17.0) against the JS: `node tests/magnetmesh_oracle.mjs <partcraft-0.17.0>/app > tests/data/magnetmesh_oracle.json`.
//! The nodes, triangles, regions and the numbers of the mesh, node for node (to 1e-9), and the size field's values.

mod p1common;

use cc_part::jv;
use cc_part::magnetmesh::{Loop, Size, Zone, mesh_profile, size_field};
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/magnetmesh_oracle.json");

fn pts(v: &Value) -> Vec<[f64; 2]> {
    jv::arr(Some(v)).iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect()
}
fn field_of(f: &Value) -> impl Fn(f64, f64) -> f64 {
    let zones = jv::arr(f.get("zones"))
        .iter()
        .map(|z| match z.get("poly") {
            Some(p) => Zone { poly: pts(p), h: jv::n(z, "h") },
            None => {
                let b = jv::arr(z.get("box"));
                Zone::from_box(
                    [
                        b[0].as_f64().unwrap_or(0.0),
                        b[1].as_f64().unwrap_or(0.0),
                        b[2].as_f64().unwrap_or(0.0),
                        b[3].as_f64().unwrap_or(0.0),
                    ],
                    jv::n(z, "h"),
                )
            }
        })
        .collect();
    size_field(jv::n(f, "base"), f.get("grow").and_then(Value::as_f64).unwrap_or(0.3), zones)
}

#[test]
fn magnetmesh_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut meshed = 0;
    for c in jv::arr(root.get("calls")) {
        let case = &c["c"];
        let name = jv::s(case, "name");
        let b = jv::arr(case.get("box"));
        let bx = [b[0].as_f64().unwrap_or(0.0), b[1].as_f64().unwrap_or(0.0), b[2].as_f64().unwrap_or(0.0), b[3].as_f64().unwrap_or(0.0)];
        let loops: Vec<Loop> = jv::arr(case.get("loops"))
            .iter()
            .map(|l| Loop { region: l["region"].as_i64().unwrap_or(0) as i32, poly: pts(&l["poly"]) })
            .collect();
        let field = case.get("field").map(field_of);
        let size = match (&field, case.get("size").and_then(Value::as_f64)) {
            (Some(f), _) => Size::Field(f),
            (None, Some(n)) => Size::Number(n),
            _ => Size::None,
        };
        let min_angle = case.get("minAngle").and_then(Value::as_f64).unwrap_or(20.0);
        let max_points = case.get("maxPoints").and_then(Value::as_u64).unwrap_or(60000) as usize;
        let want = &c["out"];
        match (mesh_profile(bx, &loops, &size, min_angle, max_points), want.get("threw")) {
            (Ok(m), None) => {
                meshed += 1;
                let s = &m.stats;
                let got = json!({"nodes": m.nodes, "tris": m.tris, "region": m.region, "stats": {"points": s.points, "tris": s.tris,
                    "minAngle": s.min_angle, "maxAngle": s.max_angle, "bandwidth": s.bandwidth, "steiner": s.steiner, "truncated": s.truncated}});
                same(want, &got, &name, &mut bad);
            }
            (Err(e), Some(w)) => {
                if w.as_str() != Some(e.as_str()) {
                    bad.push(format!("{name}: JS threw {w}, Rust {e}"));
                }
            }
            (Ok(_), Some(w)) => bad.push(format!("{name}: JS threw {w}, Rust meshed it")),
            (Err(e), None) => bad.push(format!("{name}: Rust refused with {e}, JS meshed it")),
        }
    }
    assert!(meshed >= 10, "meshed {meshed}");
    let f = size_field(
        6.0,
        0.3,
        vec![
            Zone::from_box([-6.0, -4.0, 6.0, 4.0], 1.0),
            Zone {
                poly: (0..8)
                    .map(|i| [8.0 * (std::f64::consts::PI * i as f64 / 4.0).cos(), 8.0 * (std::f64::consts::PI * i as f64 / 4.0).sin()])
                    .collect(),
                h: 2.0,
            },
        ],
    );
    for s in jv::arr(root.get("samples")) {
        let (x, y) = (jv::n(s, "x"), jv::n(s, "y"));
        same(&s["h"], &jv::num(f(x, y)), &format!("size field at {x},{y}"), &mut bad);
    }
    report("magnetmesh", &bad);
}
