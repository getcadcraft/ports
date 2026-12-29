//! scanstart/escl.js (0.17.0): `parseCapabilities`, `pickSettings`, `settingsXml` and `jobPath` against the module run under Node.
//! Expected values are the JavaScript's own:
//!   node.sh escl_oracle.mjs > tests/data/escl_oracle.json
//! (hostile capability documents, wants, settings and Location headers; the 2 MB document is rebuilt here from its description).

use cc_io_civil::escl::{Caps, Settings, Want, job_path, parse_capabilities, pick_settings, settings_xml};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/escl_oracle.json")).expect("oracle")
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "$NaN" => f64::NAN,
        Value::String(s) if s == "$Inf" => f64::INFINITY,
        Value::String(s) if s == "$-Inf" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn same_num(a: f64, b: &Value, what: &str) {
    let b = num(b);
    assert!(a == b || (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * b.abs().max(1.0), "{what}: {a} vs {b}");
}
fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}
fn check_caps(c: &Caps, w: &Value, what: &str) {
    let list =
        |k: &str| w[k].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!(c.model, w["model"].as_str().unwrap_or(""), "{what}: model");
    assert_eq!(strs(&c.sources), strs(&list("sources")), "{what}: sources");
    assert_eq!(strs(&c.colors), strs(&list("colors")), "{what}: colors");
    assert_eq!(strs(&c.formats), strs(&list("formats")), "{what}: formats");
    let r = w["resolutions"].as_array().expect("res");
    assert_eq!(c.resolutions.len(), r.len(), "{what}: resolutions");
    for (a, b) in c.resolutions.iter().zip(r) {
        same_num(*a, b, what);
    }
    same_num(c.max_w, &w["maxW"], what);
    same_num(c.max_h, &w["maxH"], what);
}

#[test]
fn capabilities_and_picks_match() {
    let o = oracle();
    let wants: Vec<Want> = o["wants"]
        .as_array()
        .expect("wants")
        .iter()
        .map(|w| Want {
            source: w["source"].as_str().map(str::to_string),
            color: w["color"].as_str().map(str::to_string),
            // a dpi that is text (`Number('abc')`) is NaN
            dpi: w.get("dpi").map(|d| if d.as_str().is_some_and(|t| !t.starts_with('$')) { f64::NAN } else { num(d) }),
            format: w["format"].as_str().map(str::to_string),
        })
        .collect();
    let mut k = 0usize;
    for (i, x) in o["xmls"].as_array().expect("xmls").iter().enumerate() {
        let text: Option<String> = match x {
            Value::String(s) if s == "$undefined" => None,
            Value::String(s) => Some(s.clone()),
            Value::Object(_) => Some(format!("{}{}", "<ColorMode>RGB24</ColorMode>".repeat(3), "z".repeat(2_100_000))),
            // null and numbers: String(x || '') of null is '' and of 5 is '5' (no tags)
            _ => None,
        };
        let caps = parse_capabilities(text.as_deref());
        check_caps(&caps, &o["caps"][i], &format!("caps {i}"));
        for (m, w) in wants.iter().enumerate() {
            let p = pick_settings(&caps, w);
            let want = &o["picked"][k];
            k += 1;
            assert_eq!(p.source, want["source"].as_str().unwrap_or(""), "pick {i}/{m} source");
            assert_eq!(p.color, want["color"].as_str().unwrap_or(""), "pick {i}/{m} color");
            assert_eq!(p.format, want["format"].as_str().unwrap_or(""), "pick {i}/{m} format");
            same_num(p.dpi, &want["dpi"], &format!("pick {i}/{m} dpi"));
            same_num(p.w, &want["w"], "w");
            same_num(p.h, &want["h"], "h");
        }
    }
}

#[test]
fn settings_documents_match() {
    let o = oracle();
    for (s, want) in o["sets"].as_array().expect("sets").iter().zip(o["xml"].as_array().expect("xml")) {
        let d = Settings::default();
        let st = Settings {
            source: s["source"].as_str().map_or(d.source, str::to_string),
            color: s["color"].as_str().map_or(d.color, str::to_string),
            format: s["format"].as_str().map_or(d.format, str::to_string),
            dpi: s.get("dpi").map_or(d.dpi, num),
            w: s.get("w").map_or(d.w, num),
            h: s.get("h").map_or(d.h, num),
        };
        let got = match settings_xml(&st) {
            Ok(x) => json!({"ok": true, "xml": x}),
            Err(e) => json!({"ok": false, "key": e.key, "detail": e.detail}),
        };
        assert_eq!(&got, want, "settingsXml {s}");
    }
}

#[test]
fn job_paths_match() {
    let o = oracle();
    let locs = o["locs"].as_array().expect("locs");
    let rss = o["rss"].as_array().expect("rss");
    let mut k = 0;
    for rs in rss {
        for l in locs {
            let loc: Option<&str> = match l {
                Value::String(s) if s == "$undefined" => None,
                Value::String(s) => Some(s.as_str()),
                Value::Number(_) => Some("5"),
                _ => None,
            };
            let rs_s = rs.as_str().filter(|s| *s != "$undefined").unwrap_or("eSCL");
            let got = job_path(loc, rs_s);
            let want = o["jobs"][k].as_str();
            k += 1;
            assert_eq!(got.as_deref(), want, "jobPath({l}, {rs})");
        }
    }
}
