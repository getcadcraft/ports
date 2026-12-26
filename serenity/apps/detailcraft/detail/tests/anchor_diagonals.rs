//! `anchorDiagonals` (drawings.js) against the JS run under node. Oracle data: tests/data/anchor_diagonals_oracle.json, made with
//! `node ad.mjs` (a script that imports app/drawings.js and asks for the diagonals of seven grid sets: unsorted, too few, tiny
//! bays that are left out, equal grids, negative places).

use cc_detail::drawings::anchor_diagonals;
use serde_json::Value;

fn grids(v: &Value) -> Vec<(String, f64)> {
    v.as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|g| (g[0].as_str().unwrap_or("").to_string(), g[1].as_f64().unwrap_or(f64::NAN)))
        .collect()
}

#[test]
fn diagonals_match() {
    let rows: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/anchor_diagonals_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(rows.len(), 7);
    for r in &rows {
        let got = anchor_diagonals(&grids(&r["c"]["x"]), &grids(&r["c"]["y"]));
        match (got, &r["v"]) {
            (None, Value::Null) => {}
            (Some(g), w) if !w.is_null() => {
                let bays = w["bays"].as_array().cloned().unwrap_or_default();
                assert_eq!(g.bays.len(), bays.len(), "{}", r["c"]);
                for (b, wb) in g.bays.iter().zip(&bays) {
                    let f = |k: &str| wb[k].as_f64().unwrap_or(f64::NAN);
                    assert_eq!((b.x0, b.y0, b.x1, b.y1), (f("x0"), f("y0"), f("x1"), f("y1")));
                    assert!((b.d - f("d")).abs() <= 1e-9 * (1.0 + b.d.abs()));
                }
                assert_eq!(
                    (g.from.as_str(), g.to.as_str()),
                    (w["overall"]["from"].as_str().unwrap_or("?"), w["overall"]["to"].as_str().unwrap_or("?"))
                );
                assert!((g.overall - w["overall"]["d"].as_f64().unwrap_or(f64::NAN)).abs() <= 1e-9 * (1.0 + g.overall.abs()));
            }
            (g, w) => panic!("{}: JS {w}, Rust {g:?}", r["c"]),
        }
    }
}
