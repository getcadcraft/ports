//! site3d-solar.js `solarMesh` and site3d-pit.js `pitMesh` / `pitLines` (0.17.0) against the modules run under Node
//! (tests/oracle_js_w4_v3/sp_oracle.mjs): tilted tables with and without a ground (piles), degenerate tables, the 6000-table cap, ramps
//! of every kind of road (none, one point, no width, undefined width) and the bench rims.
mod oracle_mesh;
mod oracle_util;
use cc_civil::site3d_landscape::Builder;
use cc_civil::site3d_solar_pit::{pit_lines, pit_mesh, solar_mesh};
use oracle_mesh::{mesh_full, owner_json};
use oracle_util::assert_same;
use serde_json::{Value, json};

#[test]
fn solar_and_pit_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/site3d_solar_pit_oracle.json")).expect("oracle json");
    let org =
        [o["origin"]["x"].as_f64().unwrap_or(0.0), o["origin"]["y"].as_f64().unwrap_or(0.0), o["origin"]["z"].as_f64().unwrap_or(0.0)];
    let exag = o["exag"].as_f64().unwrap_or(1.0);
    let l = move |x: f64, y: f64, z: f64| [x - org[0], y - org[1], (z - org[2]) * exag];
    let g = &o["ground"];
    let (z0, sx, sy, xmax) = (
        g["z0"].as_f64().unwrap_or(0.0),
        g["sx"].as_f64().unwrap_or(0.0),
        g["sy"].as_f64().unwrap_or(0.0),
        g["xmax"].as_f64().unwrap_or(0.0),
    );
    let ground = move |x: f64, y: f64| if x > xmax { None } else { Some(z0 + sx * x + sy * y) };
    let list = o["solarList"].as_array().expect("solarList");
    for c in o["solar"].as_array().expect("solar") {
        let mut b = Builder::new();
        let n = if c["ground"] == true { solar_mesh(&mut b, list, &l, Some(&ground)) } else { solar_mesh(&mut b, list, &l, None) };
        assert_eq!(n as f64, c["n"].as_f64().unwrap_or(-1.0));
        assert_same(&c["out"], &mesh_full(&b.done("k", "n")), &format!("solar ground={}", c["ground"]));
    }
    // the cap: 6100 tables ask, 6000 are drawn
    let big: Vec<Value> = vec![json!({ "id": "big", "name": "Big", "plan": { "tables": (0..6100).map(|i| {
        let (x, y) = (f64::from(i % 100) * 5.0, f64::from(i / 100) * 3.0);
        json!({ "corners": [[x, y, 21.0], [x + 4.0, y, 21.0], [x + 4.0, y + 2.0, 21.3], [x, y + 2.0, 21.3]] })
    }).collect::<Vec<_>>() } })];
    let mut bb = Builder::new();
    let n = solar_mesh(&mut bb, &big, &l, None);
    assert_eq!(n as f64, o["big"]["n"].as_f64().unwrap_or(-1.0));
    let m = bb.done("k", "n");
    assert_eq!(m.indices.len() as f64 / 3.0, o["big"]["tris"].as_f64().unwrap_or(-1.0));
    assert_same(&o["big"]["owners"], &Value::Array(m.owners.iter().map(owner_json).collect()), "big owners");

    let pits = o["pits"].as_array().expect("pits");
    let mut pb = Builder::new();
    let n = pit_mesh(&mut pb, pits, &l);
    assert_eq!(n as f64, o["pit"]["n"].as_f64().unwrap_or(-1.0));
    assert_same(&o["pit"]["out"], &mesh_full(&pb.done("k", "n")), "pit ramps");
    let lines: Vec<f64> = pit_lines(pits, &l).iter().map(|x| f64::from(*x)).collect();
    assert_same(&o["lines"], &json!(lines), "pit lines");
}
