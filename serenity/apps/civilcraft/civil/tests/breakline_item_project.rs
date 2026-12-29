//! project.js `gradeItems` (0.17.0): open design feature lines are breaklines of the proposed surface, laid in after the pads
//! (featureline.js `breaklineItem`, overlay patches), run on a ground with a pad and design lines across it, half off it, off it,
//! closed and of a single point.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs bl_oracle.mjs > ../data/breakline_item_oracle.json` from `tests/oracle_js_w4_v4`.
mod oracle_util;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};

#[test]
fn open_design_lines_are_laid_into_the_proposed_surface_as_the_javascript_does() {
    let o: Value = serde_json::from_str(include_str!("data/breakline_item_oracle.json")).unwrap_or(Value::Null);
    let mut p = Project::new();
    let mut pts = Vec::new();
    let mut n = 1usize;
    for xi in 0..=20 {
        for yi in 0..=16 {
            pts.push(Pt { n: n.to_string(), x: f64::from(xi) * 10.0, y: f64::from(yi) * 10.0, z: Some(100.0), d: "G".into(), blk: None });
            n += 1;
        }
    }
    p.set_points(pts, "ground");
    for k in ["units", "pads", "features"] {
        p.state[k] = o["state"][k].clone();
    }
    let g = p.graded();
    let items: Vec<Value> = g.items.iter().map(|i| json!({ "id": i.id, "kind": i.kind, "name": i.name, "problems": i.problems })).collect();
    assert_same(&o["items"], &json!(items), "items (merge order, kinds, problems)");
    let Some(s) = g.surface.as_ref() else { panic!("no surface") };
    let probes = [
        [20.0, 60.0],
        [40.0, 60.0],
        [60.0, 60.0],
        [80.0, 60.0],
        [100.0, 60.0],
        [150.0, 100.0],
        [170.0, 100.0],
        [190.0, 100.0],
        [60.0, 45.0],
        [60.0, 75.0],
        [120.0, 120.0],
        [10.0, 10.0],
        [60.0, 20.0],
    ];
    let z: Vec<Value> = probes.iter().map(|q| s.elevation_at(q[0], q[1], 1e-6).map_or(Value::Null, |v| json!(v))).collect();
    assert_same(&o["z"], &json!(z), "surface elevations at the probes");
    assert_same(&o["notes"], &json!(g.notes), "notes");
    assert_same(&o["errors"], &json!(g.errors), "errors");
    assert_eq!(s.tris.len() / 3, o["tris"].as_u64().unwrap_or(0) as usize);
    assert_eq!(g.regions.len() as u64, o["regions"].as_u64().unwrap_or(0));
}
