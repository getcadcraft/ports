//! site3d-design.js (0.17.0) `designSplit` against the module run under Node (tests/oracle_js_w4_v3/dz_oracle.mjs): a ground and a
//! proposed surface (a pad raised, a ditch, a strip beyond the ground), split by whole triangles, with a tolerance, and along outlines.
mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::site3d_design::{DESIGN_TOL, design_split};
use cc_civil::tin::Surface;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn surf(v: &Value) -> Surface {
    Surface::new(
        nums(&v["X"]),
        nums(&v["Y"]),
        nums(&v["Z"]),
        nums(&v["tris"]).iter().map(|x| *x as u32).collect(),
        v["ox"].as_f64().unwrap_or(0.0),
        v["oy"].as_f64().unwrap_or(0.0),
    )
}
fn raw(s: &Option<Surface>) -> Value {
    match s {
        None => Value::Null,
        Some(s) => json!({ "X": s.x.to_vec(), "Y": s.y.to_vec(), "Z": s.z.to_vec(), "tris": s.tris.to_vec(), "ox": s.ox, "oy": s.oy }),
    }
}

#[test]
fn design_split_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_design_oracle.json")).expect("oracle json");
    let (eg, fg) = (surf(&o["eg"]), surf(&o["fg"]));
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        let (e, f) = match name {
            "nosurface" => (Some(&eg), None),
            "nosurface2" => (None, Some(&fg)),
            _ => (Some(&eg), Some(&fg)),
        };
        let tol = c["args"]["tol"].as_f64().unwrap_or(DESIGN_TOL);
        let rings: Option<Vec<Vec<P2>>> = c["args"].get("rings").and_then(Value::as_array).map(|rs| {
            rs.iter()
                .map(|r| {
                    r.as_array()
                        .map(|r| r.iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0) }).collect())
                        .unwrap_or_default()
                })
                .collect()
        });
        let r = design_split(e, f, tol, rings.as_deref());
        // not ok: the JS result has no `proposed` / `clipped` at all (undefined, dropped by JSON)
        let mut got = json!({
            "ok": r.ok, "why": r.why, "proposed": raw(&r.proposed), "clipped": raw(&r.clipped),
            "nProposed": if r.ok { json!(r.n_proposed) } else { Value::Null },
            "nClipped": if r.ok { json!(r.n_clipped) } else { Value::Null },
            "nKept": if r.ok { json!(r.n_kept) } else { Value::Null },
        });
        if !r.ok
            && let Some(m) = got.as_object_mut()
        {
            m.remove("proposed");
            m.remove("clipped");
        }
        assert_same(&c["r"], &got, name);
    }
}
