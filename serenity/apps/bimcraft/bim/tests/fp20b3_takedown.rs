// Oracle test for load-takedown.js takedown: expected values come from the JavaScript
// (node tests/fp20b3_takedown_oracle.mjs tests/data/fp20b3_takedown_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::load_takedown::{TakedownInput, takedown};
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp20b3_takedown_oracle.json");

fn run(name: &str, a: &[J]) -> Option<J> {
    if name != "takedown" {
        return None;
    }
    let r = takedown(&TakedownInput::from_json(a.first()?));
    let mut sup = Map::new();
    for (id, o) in &r.supports {
        sup.insert(
            id.clone(),
            json!({"area": o.area, "dead": o.dead, "live": o.live, "totalDead": o.total_dead, "totalLive": o.total_live}),
        );
    }
    let foots: Vec<J> =
        r.footings.iter().map(|f| json!({"id": f.id, "dead": f.dead, "live": f.live, "total": f.total, "pressure": f.pressure})).collect();
    let finds: Vec<J> = r
        .findings
        .iter()
        .map(|f| {
            let mut m = Map::new();
            m.insert("code".into(), json!(f.code));
            m.insert("id".into(), json!(f.id));
            if !f.level.is_empty() {
                m.insert("level".into(), json!(f.level));
            }
            if let Some(k) = f.kn {
                m.insert("kN".into(), json!(k));
            }
            if let Some(p) = f.at {
                m.insert("at".into(), json!(p));
            }
            J::Object(m)
        })
        .collect();
    let floors: Vec<J> = r
        .floors
        .iter()
        .map(|f| {
            let sum: i64 = f.owner.iter().enumerate().map(|(i, v)| i64::from(*v) * ((i as i64 % 7) + 1)).sum();
            json!({"id": f.id, "level": f.level, "area": f.area, "shared": f.shared, "cell": f.cell, "cellY": f.cell_y, "x0": f.x0, "y0": f.y0,
                   "nx": f.nx, "ny": f.ny, "supportIds": f.support_ids, "ownerLen": f.owner.len(), "ownerSum": sum,
                   "ownerMissing": f.owner.iter().filter(|v| **v < 0).count()})
        })
        .collect();
    Some(json!({"supports": sup, "footings": foots, "findings": finds, "floors": floors}))
}

#[test]
fn fp20b3_takedown() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
