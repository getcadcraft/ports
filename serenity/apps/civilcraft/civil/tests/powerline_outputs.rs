//! powerline/outputs.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node out_oracle.mjs > tests/data/powerline_outputs_oracle.json
//! The file also holds the inputs the script used (an analysis shaped like checks.js analyzeLine's result, a library,
//! two lines, routes, equipment and obstacles), so both sides read the same data. In metres and in feet: stringing
//! rows and CSV, support rows and CSV, quantities (rows, CSV, TakeoffCraft file), GIS features and groups.

mod oracle_util;
use cc_civil::powerline_outputs as po;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::HashMap;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/powerline_outputs_oracle.json")).expect("oracle")
}
fn lib_of(o: &Value) -> HashMap<String, Value> {
    o["input"]["lib"].as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

#[test]
fn stringing_and_supports() {
    let o = oracle();
    let (a, line, lib) = (&o["input"]["analysis"], &o["input"]["line"], lib_of(&o));
    let cases = &o["input"]["state"]["rules"]["cases"];
    for (i, u) in ["m", "ft"].iter().enumerate() {
        let s = &o["stringing"][i];
        assert_same(&s["rows"], &Value::Array(po::stringing_rows(a, u)), "stringing rows");
        assert_eq!(s["csv"].as_str(), Some(po::stringing_csv(a, Some(line), u).as_str()), "stringing csv {u}");
        assert_same(&s["none"], &Value::Array(po::stringing_rows(&Value::Null, u)), "stringing none");
        assert_eq!(s["csv0"].as_str(), Some(po::stringing_csv(&json!({}), None, u).as_str()));
        let p = &o["support"][i];
        assert_same(&p["rows"], &Value::Array(po::support_rows(a, Some(line), &lib, u, Some(cases))), "support rows");
        assert_eq!(p["csv"].as_str(), Some(po::support_table_csv(a, Some(line), &lib, u, Some(cases)).as_str()), "support csv {u}");
        assert_same(&p["none"], &Value::Array(po::support_rows(&Value::Null, None, &lib, u, None)), "support none");
    }
}

#[test]
fn quantities_and_geo() {
    let o = oracle();
    let (state, lib) = (&o["input"]["state"], lib_of(&o));
    let mut st = state.clone();
    st["lines"] = json!([o["input"]["line"], o["input"]["line2"]]);
    let analyses: HashMap<String, Value> = [("L1".to_string(), o["input"]["analysis"].clone())].into_iter().collect();
    for (i, u) in ["m", "ft"].iter().enumerate() {
        let rows = po::quantities(&st, &analyses, &lib, u);
        let q = &o["qty"][i];
        assert_same(&q["rows"], &Value::Array(rows.iter().map(po::QRow::to_json).collect()), "qty rows");
        assert_eq!(q["csv"].as_str(), Some(po::quantities_csv(&rows).as_str()), "qty csv {u}");
        assert_same(&q["take"], &po::takeoff_quantities(&rows, &"P".repeat(300), "2026-01-01T00:00:00Z"), "takeoff");
        assert_same(
            &q["none"],
            &Value::Array(po::quantities(&json!({}), &HashMap::new(), &lib, u).iter().map(po::QRow::to_json).collect()),
            "qty none",
        );
        let g = &o["geo"][i];
        let fc = po::geo_features(&st, &analyses, &lib, u);
        assert_same(&g["fc"], &fc, "geo features");
        assert_same(&g["groups"], &Value::Array(po::geo_groups(&fc, &|x, y| (x + 1000.0, y * 2.0))), "geo groups");
        assert_same(&g["ident"], &Value::Array(po::geo_groups(&fc, &|x, y| (x, y))), "geo groups identity");
        assert_same(&g["empty"], &po::geo_features(&json!({}), &HashMap::new(), &lib, u), "geo empty");
        assert_same(&g["groups0"], &Value::Array(po::geo_groups(&Value::Null, &|x, y| (x, y))), "geo groups null");
    }
    let layers: Vec<Value> = po::GEO_LAYERS
        .iter()
        .map(|l| json!([l.kind, l.geom, l.label, l.fields.iter().map(|f| json!([f.0, f.1])).collect::<Vec<_>>()]))
        .collect();
    assert_same(&o["consts"], &json!([po::JUMPER_PCT, layers]), "consts");
}
