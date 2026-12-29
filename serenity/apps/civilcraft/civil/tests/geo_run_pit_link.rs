//! geo-run.js (0.17.0) `runPit`, `pitLoops`, `runLink`, `runCover` on saved items (feet and metres, over a surface or none) against the
//! module run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs tests/oracle_js_w4_v2/gr_oracle.mjs > tests/data/geo_run_pit_link_oracle.json`.
mod oracle_util;
use cc_civil::geo_run_pit_link::*;
use cc_civil::mining::Model;
use cc_civil::tin::{ZPt, build_surface};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// What `JSON.stringify` makes of the sentinels for NaN and the infinities: null.
fn plain(v: Value) -> Value {
    match v {
        Value::String(s) if s.starts_with('$') && matches!(s.as_str(), "$NaN" | "$Inf" | "$-Inf") => Value::Null,
        Value::Array(a) => Value::Array(a.into_iter().map(plain).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, x)| (k, plain(x))).collect()),
        x => x,
    }
}
fn nums(v: &Value) -> Vec<f64> {
    list(v).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}

fn load() -> (Value, cc_civil::tin::Surface) {
    let o: Value = serde_json::from_str(include_str!("data/geo_run_pit_link_oracle.json")).unwrap_or(Value::Null);
    let pts: Vec<ZPt> = list(&o["pts"])
        .iter()
        .map(|p| ZPt { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN), z: p["z"].as_f64() })
        .collect();
    let Some(surface) = build_surface(&pts, &[], None, 0.0).surface else { panic!("no surface") };
    (o, surface)
}

#[test]
fn pits_match_the_javascript() {
    let (o, _) = load();
    let cases = list(&o["pits"]);
    assert_eq!(cases.len(), 14);
    for (n, c) in cases.iter().enumerate() {
        let units = c["units"].as_str().unwrap_or("m");
        let got = run_pit(&c["item"], units);
        if !c["err"].is_null() {
            assert!(got.is_err(), "pit {n} should fail like the JavaScript");
            continue;
        }
        let Ok(got) = got.map(plain) else { panic!("pit {n}") };
        assert_same(&c["out"], &got, &format!("pit {n}"));
        let m = &got["model"];
        let sz = nums(&m["size"]);
        let og = nums(&m["origin"]);
        let mut model = Model::new(
            m["nx"].as_u64().unwrap_or(0) as usize,
            m["ny"].as_u64().unwrap_or(0) as usize,
            m["nz"].as_u64().unwrap_or(0) as usize,
            [sz[0], sz[1], sz[2]],
            [og[0], og[1], og[2]],
            1.0,
        );
        model.density = nums(&m["density"]);
        let mined: Vec<u8> = nums(&got["result"]["mined"]).iter().map(|v| *v as u8).collect();
        assert_same(&c["loops"], &plain(Value::Array(pit_loops(&model, &mined))), &format!("loops {n}"));
    }
}

#[test]
fn links_match_the_javascript() {
    let (o, surface) = load();
    let cases = list(&o["links"]);
    assert_eq!(cases.len(), 24);
    for (n, c) in cases.iter().enumerate() {
        let g = if c["ground"] == json!(true) { Some(&surface) } else { None };
        assert_same(&c["out"], &plain(run_link(&c["item"], c["units"].as_str().unwrap_or("m"), g)), &format!("link {n}"));
    }
}

#[test]
fn covers_match_the_javascript() {
    let (o, surface) = load();
    let cases = list(&o["covers"]);
    assert_eq!(cases.len(), 20);
    for (n, c) in cases.iter().enumerate() {
        let g = if c["ground"] == json!(true) { Some(&surface) } else { None };
        assert_same(&c["out"], &plain(run_cover(&c["item"], c["units"].as_str().unwrap_or("m"), g)), &format!("cover {n}"));
    }
}
