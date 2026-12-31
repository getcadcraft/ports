//! hatch.rs `boundary_at` with a view (hatch.js `boundaryAt`: what is on screen is searched first, and stands only when the area found lies wholly on
//! screen, else the whole drawing is searched; CadCraft 0.17.0) against the JavaScript. `tests/data/boundary_within_oracle.json` was made by
//! `node tests/oracle_js/boundary_within_oracle.mjs <0.17.0 app dir> > tests/data/boundary_within_oracle.json`: 17 drawings (an area split off
//! screen, one wholly on screen, a view the size of the area, islands, a circle, open shapes, nothing, a crossing line, the point on an edge or outside).

use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
use cc_cad_geom::hatch::boundary_at;
use cc_geom::P2;
use serde_json::Value;

#[test]
fn the_view_does_not_change_the_boundary() {
    let w: Vec<Value> = serde_json::from_str(include_str!("data/boundary_within_oracle.json")).unwrap();
    assert!(w.len() >= 17);
    for c in &w {
        let name = c["name"].as_str().unwrap();
        let ents: Vec<Entity> = c["entities"].as_array().unwrap().iter().map(Entity::from_value).collect();
        let refs: Vec<&Entity> = ents.iter().collect();
        let f = |v: &Value, k: &str| v[k].as_f64().unwrap();
        let within = (!c["within"].is_null()).then(|| Bounds {
            min_x: f(&c["within"], "minX"),
            min_y: f(&c["within"], "minY"),
            max_x: f(&c["within"], "maxX"),
            max_y: f(&c["within"], "maxY"),
        });
        let got = boundary_at(&refs, P2::new(f(&c["pt"], "x"), f(&c["pt"], "y")), None, within.as_ref());
        match (&got, c["r"].get("loops"), c["r"].get("error")) {
            (Ok(loops), Some(want), _) => {
                let want = want.as_array().unwrap();
                assert_eq!(loops.len(), want.len(), "{name}: loops");
                for (l, wl) in loops.iter().zip(want) {
                    let wl = wl.as_array().unwrap();
                    assert_eq!(l.len(), wl.len(), "{name}: loop length");
                    for (a, b) in l.iter().zip(wl) {
                        let b = b.as_f64().unwrap();
                        assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{name}: {a} vs {b}");
                    }
                }
            }
            (Err(e), _, Some(want)) => assert_eq!(e.code(), want.as_str().unwrap(), "{name}"),
            other => panic!("{name}: {other:?}"),
        }
    }
}
