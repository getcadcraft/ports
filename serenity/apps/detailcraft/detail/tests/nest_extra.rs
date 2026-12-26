//! `spliceList` and `plateCutTable` (nest.js) against the JS run under node. Oracle data: tests/data/nest_extra_oracle.json, made
//! with `node ns.mjs` (a script that imports app/nest.js: nests two profile groups with spliced members, and lists four plates, a
//! shaped one with a cutout among them). Node has no language catalog, so a header or label cell it gives as a catalog key
//! (`nest.…`) is only checked to be non-empty here.

use cc_detail::nest::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/nest_extra_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn table(v: &Value) -> Vec<Vec<String>> {
    list(v).iter().map(|r| list(r).iter().map(|c| c.as_str().unwrap_or("?").to_string()).collect()).collect()
}
fn same_table(got: &[Vec<String>], want: &[Vec<String>]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert_eq!(g.len(), w.len());
        for (a, b) in g.iter().zip(w) {
            if b.starts_with("nest.") {
                assert!(!a.is_empty(), "a label");
            } else {
                assert_eq!(a, b, "row {g:?} vs {w:?}");
            }
        }
    }
}
fn groups(o: &Value, key: &str) -> Vec<Vec<Vec<SplicedCut>>> {
    list(&o[key])
        .iter()
        .map(|g| {
            list(&g["bars"])
                .iter()
                .map(|b| {
                    list(&b["cuts"])
                        .iter()
                        .map(|c| SplicedCut {
                            mark: c["mark"].as_str().unwrap_or("").to_string(),
                            length: c["length"].as_f64().unwrap_or(f64::NAN),
                            of: c["of"].as_str().map(str::to_string),
                            seg: c["seg"].as_f64().unwrap_or(0.0),
                            at: c["at"].as_f64().unwrap_or(0.0),
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

#[test]
fn spliced_members_are_listed() {
    let o = oracle();
    let got = splice_list(&groups(&o, "groups"));
    let want = list(&o["list"]);
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(g.mark, w["mark"].as_str().unwrap_or("?"));
        assert_eq!((g.length, g.count), (w["length"].as_f64().unwrap_or(-1.0), w["count"].as_f64().unwrap_or(-1.0)));
        assert_eq!(g.at, list(&w["at"]).iter().map(|v| v.as_f64().unwrap_or(-1.0)).collect::<Vec<_>>());
    }
    same_table(&splice_table(&groups(&o, "groups")), &table(&o["tables"]));
    assert!(splice_list(&groups(&o, "none")).is_empty());
    assert!(splice_table(&groups(&o, "none")).is_empty());
}

#[test]
fn plates_are_tabled() {
    let o = oracle();
    let rows = list(&o["rows"]);
    assert_eq!(rows.len(), 2);
    let plates: Vec<PlateRow> = rows
        .iter()
        .map(|r| PlateRow {
            mark: r["mark"].as_str().unwrap_or("").to_string(),
            count: r["count"].as_f64().unwrap_or(0.0),
            t: r["t"].as_f64(),
            b: r["b"].as_f64(),
            material: r["material"].as_str().unwrap_or("").to_string(),
            length: r["length"].as_f64().unwrap_or(0.0),
            outline: if r["outline"].is_null() { None } else { Some(&r["outline"]) },
            weight: r["weight"].as_f64().unwrap_or(0.0),
        })
        .collect();
    same_table(&plate_rows_table(&plates), &table(&o["plates"]));
    assert!(plate_rows_table(&[]).is_empty());
    assert!(list(&o["platesNone"]).is_empty());
}
