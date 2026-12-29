// Oracle test for design-checks.js (and the parts of living-checks.js it reads): expected values come from the JavaScript
// (node tests/fp20b3_design_oracle.mjs tests/data/fp20b3_design_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::design_checks as d;
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp20b3_design_oracle.json");

fn objs(v: &J) -> J {
    v.clone()
}
fn run(name: &str, a: &[J]) -> Option<J> {
    if name == "readTypedLimits" {
        return Some(d::read_typed_limits(None));
    }
    if matches!(name, "isSmallRoomName" | "isBedroomName" | "wordsOf") {
        let owned: Vec<String> = a.iter().map(|x| if x.is_null() { String::new() } else { x.as_str().unwrap_or("").to_string() }).collect();
        let t: Vec<&str> = owned.iter().map(String::as_str).collect();
        return Some(match name {
            "isSmallRoomName" => json!(d::is_small_room_name(&t)),
            "isBedroomName" => json!(d::is_bedroom_name(&t)),
            _ => json!(d::words_of(&t)),
        });
    }
    let a0 = a.first()?;
    let lim = |i: usize| d::clean_limits(a.get(i).unwrap_or(&J::Null));
    Some(match name {
        "openingChecks" => json!(d::opening_checks(a0, &lim(1))),
        "stairChecks" => json!(d::stair_checks(a0, &lim(1))),
        "edgeChecks" => json!(d::edge_checks(a0, &lim(1))),
        "roomChecks" => {
            let (f, n) = d::room_checks(a0, &lim(1));
            json!({"findings": f, "counted": n})
        }
        "bedroomChecks" => {
            let (f, n) = d::bedroom_checks(a0);
            json!({"findings": f, "counted": n})
        }
        "stairLevelChecks" => json!(d::stair_level_checks(a0)),
        "outsideWalls" => json!(d::outside_walls(a0)),
        "entryChecks" => json!(d::entry_checks(a0)),
        "runDesignChecks" => d::run_design_checks(a0, a.get(1).unwrap_or(&J::Null), &d::Extra::default()),
        "roomHasWayIn" => json!(d::room_has_way_in(a0, a.get(1)?)),
        "headroomOf" => match d::headroom_of(a0, a.get(1)?.as_array()?) {
            Some((h, i, at)) => json!({"height": h, "slab": a.get(1)?[i]["guid"], "at": {"x": at[0], "y": at[1], "z": at[2]}}),
            None => J::Null,
        },
        "cleanLimits" => {
            let c = d::clean_limits(a0);
            let values: Map<String, J> = c.values.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            let from: Map<String, J> = c.from.iter().map(|(k, y)| (k.clone(), json!(if *y { "yours" } else { "start" }))).collect();
            let problems: Vec<J> = c.problems.iter().map(|(f, lo, hi)| json!({"field": f, "lo": lo, "hi": hi})).collect();
            json!({"values": values, "from": from, "problems": problems})
        }
        "basisOf" => {
            let k = a0.as_str()?;
            let mut c = d::clean_limits(&J::Null);
            if let Some(o) = a.get(1).and_then(J::as_object) {
                for (f, v) in o {
                    if v == "yours" {
                        if let Some(e) = c.from.iter_mut().find(|x| x.0 == *f) {
                            e.1 = true;
                        }
                    }
                }
            }
            d::basis_of(k, &c)
        }
        "roomAreaText" => json!(d::room_area_text(a0.as_f64()?, a.get(1)?.as_bool()?)),
        "wallPoint" | "cornerAt" => {
            let w = |v: &J| d::wall_of(v);
            if name == "wallPoint" {
                json!(d::wall_point(&w(a0), a.get(1)?.as_f64()?))
            } else {
                let walls: Vec<d::Wall> = a.get(1)?.as_array()?.iter().map(|x| d::wall_of(x)).collect();
                json!(d::corner_at(&w(a0), &walls, a.get(2)?.as_str()? == "a"))
            }
        }
        "fixtureKindOf" => d::fixture_kind_of(a0, a.get(1)?).map_or(J::Null, |k| json!(k)),
        "roleOf" => d::role_of(a0, a.get(1)?).map_or(J::Null, |k| json!(k)),
        "kindNamed" => d::kind_named(a0.as_str()?).map_or(J::Null, |k| json!(k)),
        "fixtureCount" => json!(d::fixture_count(a0.as_array()?, a.get(1)?)),
        "fixtureTable" => {
            let t = d::fixture_table(a0.as_str().unwrap_or(""));
            if a0.as_str().is_some_and(|x| x.len() > 10000) {
                // the oracle summarises this one: counts and the last error
                let (r, e) = (t["rows"].as_array()?, t["errors"].as_array()?);
                json!({"rows": r.len(), "errors": e.len(), "last": e.last()})
            } else {
                t
            }
        }
        "fixtureCompare" => {
            d::fixture_compare(a0.as_array()?, a.get(1)?.as_array()?, a.get(2).and_then(J::as_array).map_or(&[], Vec::as_slice))
        }
        _ => return None,
    })
}

#[test]
fn fp20b3_design_checks() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let inputs = doc["inputs"].clone();
    let mut bad = Vec::new();
    let mut ran = 0;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        let f = c["fn"].as_str().unwrap_or("");
        let args: Vec<J> = c["args"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|x| match x.get("$ref").and_then(J::as_str) {
                Some(r) => objs(&inputs[r]),
                None => x.clone(),
            })
            .collect();
        if f == "fixtureTable" && args.first().is_some_and(J::is_null) {
            // the JavaScript's String(null || '') is ''
        }
        match run(f, &args) {
            None => bad.push(format!("case {i}: no Rust function for {f}")),
            Some(got) => {
                ran += 1;
                if let Err(e) = fp19f_common::same(&c["out"], &got, &format!("{f}#{i}")) {
                    bad.push(e);
                }
            }
        }
    }
    assert!(ran > 400, "only {ran} cases ran");
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
