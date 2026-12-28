//! freeroom.js against the JS run under node. Oracle data: tests/data/freeroom_oracle.json, made with
//! `node --import ./reg.mjs o_free.mjs freeroom_oracle.json` (40 pseudo-random sets of boxes on five areas, scored five ways).

use cc_detail::freeroom::{Rect, free_room};
use serde_json::Value;

fn r(v: &Value) -> Rect {
    let n = |k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    Rect { x0: n("x0"), y0: n("y0"), x1: n("x1"), y1: n("y1") }
}
#[test]
fn rooms_match() {
    let rows: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/freeroom_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(rows.len(), 200);
    let mut found = 0;
    for row in &rows {
        let boxes: Vec<Rect> = row["boxes"].as_array().cloned().unwrap_or_default().iter().map(r).collect();
        let score = |name: &str| -> Box<dyn Fn(f64, f64) -> f64> {
            match name {
                "area" => Box::new(|w, h| w * h),
                "min" => Box::new(|w: f64, h: f64| w.min(h)),
                "big" => Box::new(|w, h| if w >= 60.0 && h >= 40.0 { w * h } else { 0.0 }),
                "wide" => Box::new(|w, h| if w / h > 1.5 { w } else { 0.0 }),
                _ => Box::new(|_, _| 0.0),
            }
        };
        let f = score(row["name"].as_str().unwrap_or(""));
        let got = free_room(&boxes, &r(&row["area"]), &*f);
        match (got, &row["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                found += 1;
                let want = r(w);
                for (a, b) in [(g.x0, want.x0), (g.y0, want.y0), (g.x1, want.x1), (g.y1, want.y1)] {
                    assert!((a - b).abs() < 1e-9, "{row}: {g:?} vs {want:?}");
                }
            }
            (None, w) => panic!("none vs {w}"),
        }
    }
    assert!(found > 60);
}
