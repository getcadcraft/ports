//! collector.js (0.17.0) against the module run under Node.
//! Oracle: `node scratch/col_oracle.mjs > tests/data/collector_oracle.json` (readCollector, jobPoints, toObservations, reduce on
//! RW5, GSI, JobXML and CSV text, hostile lines included; NaN is null in the JSON).
use cc_io_civil::collector::*;
use serde_json::{Value, json};

#[path = "../../civil/tests/oracle_util/mod.rs"]
mod oracle_util;
use oracle_util::assert_same;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/collector_oracle.json")).unwrap_or(Value::Null)
}

/// The XML error text is the JS's catalog key under Node (no catalog loaded there) and the localized sentence here.
fn norm(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(m) = v["problems"].as_array_mut().and_then(|p| p.iter_mut().find(|q| q["code"] == json!("col.xml"))) {
        assert!(m["message"].as_str().is_some_and(|s| !s.is_empty()));
        m["message"] = Value::Null;
    }
    v
}

#[test]
fn readers_reductions_and_observations_match_the_javascript() {
    let o = oracle();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 19);
    for (i, c) in cases.iter().enumerate() {
        let key = c["key"].as_str().unwrap_or("");
        let text = if key.is_empty() { "" } else { o["inputs"][key].as_str().unwrap_or("") };
        let opts = ReadOpts { format: c["f"].as_str().map(str::to_string), angle: c["o"]["angle"].as_str().map(str::to_string) };
        let job = read_collector(text, &opts);
        assert_same(&norm(&o["reads"][i]), &norm(&job.to_value()), &format!("read {i}"));
        assert_same(&norm(&o["jp"][i]), &norm(&job_points(&job).to_value()), &format!("jobPoints {i}"));
        assert_same(&o["obs"][i], &to_observations(&job, &ObsOpts::default()), &format!("toObservations {i}"));
        assert_same(&o["red"][i], &reduce(&job.setups, &job.points, 1.0001).to_value(), &format!("reduce {i}"));
    }
    let job = read_collector(o["inputs"]["rw5"].as_str().unwrap_or(""), &ReadOpts::default());
    assert_same(&o["obsOpts"], &to_observations(&job, &ObsOpts { sd_dir: 0.001, sd_dist: 0.01, sd_ctrl: 0.02 }), "obs options");
}

#[test]
fn sniffing_and_dotted_angles_match_the_javascript() {
    let o = oracle();
    for row in o["sniff"].as_array().cloned().unwrap_or_default() {
        assert_eq!(json!(sniff(row[0].as_str().unwrap_or(""))), row[1], "sniff {}", row[0]);
    }
    for row in o["dms"].as_array().cloned().unwrap_or_default() {
        let v = row[0].as_f64().unwrap_or(f64::NAN);
        assert_same(&row[1], &json!(dms_dotted(v)), &format!("dms {v}"));
    }
}
