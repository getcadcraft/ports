//! `pointGrid` (connections.js) against the JS run under node. Oracle data: tests/data/point_grid_oracle.json, made with
//! `node pg.mjs` (a script that imports app/connections.js, adds 65 points (60 pseudo-random, then the origin, minus zero, ±cell
//! corners and a NaN) to grids of four cell sizes and asks for the neighbours of each).

use cc_detail::connections::PointGrid;
use serde_json::Value;

fn pt(v: &Value) -> [f64; 3] {
    let n = |i: usize| match &v[i] {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@negzero" => -0.0,
        x => x.as_f64().unwrap_or(f64::NAN),
    };
    [n(0), n(1), n(2)]
}

#[test]
fn neighbours_come_in_the_js_order() {
    let rows: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/point_grid_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(rows.len(), 4);
    for r in &rows {
        let mut g = PointGrid::new(r["cell"].as_f64().unwrap_or(1.0));
        let pts: Vec<[f64; 3]> = r["pts"].as_array().cloned().unwrap_or_default().iter().map(pt).collect();
        assert_eq!(pts.len(), 65);
        for (i, p) in pts.iter().enumerate() {
            g.add(i, *p);
        }
        for (i, p) in pts.iter().enumerate() {
            let want: Vec<usize> =
                r["near"][i].as_array().cloned().unwrap_or_default().iter().map(|v| v.as_u64().unwrap_or(9999) as usize).collect();
            assert_eq!(g.near(*p), want, "cell {} point {i}", r["cell"]);
        }
    }
}
