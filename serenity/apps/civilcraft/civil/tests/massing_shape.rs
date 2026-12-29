//! massing.js `measureMass` and `shapedMesh` (0.17.0) against the module run under Node (tests/oracle_js_w4_v3/ms_oracle.mjs): the four base rules over a
//! sloping, a partly missing and no ground, and the shapes a host may hand over (placed, moved, turned, with another corner count, and malformed ones).
mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::massing::Mass;
use cc_civil::massing_shape::{SHAPE_MAX_TRIANGLES, measure_mass, shaped_mesh};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn sum_of(a: &[f64]) -> Value {
    let (mut s, mut w) = (0.0, 0.0);
    for (i, v) in a.iter().enumerate() {
        s += v;
        w += v * ((i % 13) as f64 + 1.0);
    }
    json!({ "n": a.len(), "sum": s, "wsum": w, "first": a.iter().take(12).collect::<Vec<_>>(), "last": a.iter().skip(a.len().saturating_sub(12)).collect::<Vec<_>>() })
}
fn mass(m: &Value) -> Mass {
    Mass {
        id: m["id"].as_str().map(str::to_string),
        name: m["name"].as_str().unwrap_or("").to_string(),
        pts: m["pts"]
            .as_array()
            .map(|a| a.iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN) }).collect())
            .unwrap_or_default(),
        floors: m["floors"].as_f64().unwrap_or(1.0),
        floor_height: m["floorHeight"].as_f64().unwrap_or(3.0),
        base: m["base"].as_str().unwrap_or("").to_string(),
        ground: m["ground"].as_str().unwrap_or("").to_string(),
        use_: m["use"].as_str().unwrap_or("").to_string(),
        parcel: None,
    }
}

#[test]
fn measure_mass_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/massing_shape_oracle.json")).expect("oracle json");
    assert_eq!(o["maxTriangles"].as_u64(), Some(SHAPE_MAX_TRIANGLES as u64));
    let slope = |x: f64, y: f64| Some(40.0 + 0.05 * (x - 100.0) + 0.02 * (y - 200.0) + 0.3 * (x / 7.0).sin());
    let nan = |x: f64, _y: f64| if x > 110.0 { None } else { Some(41.0) };
    for c in o["measures"].as_array().expect("measures") {
        let name = format!("{}/{}", c["base"].as_str().unwrap_or("?"), c["ground"].as_str().unwrap_or("?"));
        let m = mass(&c["mass"]);
        let r = match c["ground"].as_str() {
            Some("slope") => measure_mass(&m, Some(&slope)),
            Some("nan") => measure_mass(&m, Some(&nan)),
            _ => measure_mass(&m, None),
        };
        let ground = r.ground.as_ref().map_or(Value::Null, |g| {
            let flat: Vec<f64> = g.samples.iter().flat_map(|q| [q.x, q.y, q.z, q.d_a]).collect();
            json!({ "min": g.min, "max": g.max, "mean": g.mean, "n": g.n, "missing": g.missing, "cellArea": g.cell_area, "samples": sum_of(&flat) })
        });
        let levels: Vec<Value> = r.levels.iter().map(|l| json!({ "n": l["n"], "z": l["z"], "top": l["top"], "h": l["h"] })).collect();
        let got = json!({ "ground": ground, "z0": r.z0, "zBottom": r.z_bottom, "fill": r.fill, "cut": r.cut, "levels": levels });
        assert_same(&c["out"], &got, &name);
    }
}

#[test]
fn shaped_mesh_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/massing_shape_oracle.json")).expect("oracle json");
    for c in o["shapes"].as_array().expect("shapes") {
        let name = c["name"].as_str().unwrap_or("?");
        let r = shaped_mesh(Some(&c["shape"]).filter(|s| !s.is_null()), &mass(&c["mass"]), c["z0"].as_f64().unwrap_or(0.0));
        let f = |v: &[f32]| -> Vec<f64> { v.iter().map(|x| f64::from(*x)).collect() };
        let got = r.map_or(Value::Null, |m| json!({ "positions": sum_of(&f(&m.positions)), "normals": sum_of(&f(&m.normals)), "indices": sum_of(&m.indices.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()) }));
        assert_same(&c["out"], &got, name);
    }
}
