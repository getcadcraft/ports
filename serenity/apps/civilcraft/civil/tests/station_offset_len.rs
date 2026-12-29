//! station-offset.js (0.17.0) `fromBearing` and `readCoord` with typed lengths (marks and arithmetic: 12'6", 450 mm, 4+7/16),
//! now through the real `readLength` port (`units_length`). Expected values are the JavaScript's own:
//!   node.sh so2_oracle.mjs > tests/data/station_offset_len_oracle.json

mod oracle_util;
use cc_civil::js::jnum;
use cc_civil::station_offset as so;
use oracle_util::assert_same;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/station_offset_len_oracle.json")).expect("oracle")
}

#[test]
fn typed_distances_and_coordinates() {
    let o = oracle();
    let dists: Vec<so::Dist> = o["in"]["dists"]
        .as_array()
        .expect("dists")
        .iter()
        .map(|d| match d {
            Value::Number(n) => so::Dist::Num(n.as_f64().unwrap_or(f64::NAN)),
            Value::String(s) if s == "$undefined" => so::Dist::Missing,
            Value::String(s) => so::Dist::Text(s.clone()),
            _ => so::Dist::Missing,
        })
        .collect();
    let bears: Vec<String> = o["in"]["bears"].as_array().expect("bears").iter().map(|b| b.as_str().unwrap_or("").to_string()).collect();
    let mut got = Vec::new();
    for unit in ["ft", "m"] {
        for b in &bears {
            for d in &dists {
                got.push(so::from_bearing_typed(Some((10.0, 20.0)), b, d, unit));
            }
        }
    }
    assert_same(&o["fb"], &Value::Array(got), "fromBearing");
    let coords: Vec<Option<String>> = o["in"]["coords"]
        .as_array()
        .expect("coords")
        .iter()
        .map(|c| c.as_str().filter(|s| *s != "$undefined").map(str::to_string))
        .collect();
    let mut got = Vec::new();
    for unit in ["ft", "m"] {
        for c in &coords {
            got.push(c.as_ref().and_then(|c| so::read_coord_typed(c, unit)).map_or(Value::Null, jnum));
        }
    }
    assert_same(&o["rc"], &Value::Array(got), "readCoord");
}
