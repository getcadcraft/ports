//! landscape/grade.js (0.17.0) `gradeItems`: grading objects, paving, planted areas with a level and freeform objects that cut, in the
//! stack's order, each item's patch on a surface (summarised: counts, sums, names), against the module run under Node.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs tests/oracle_js_w4_v2/lg2_oracle.mjs > tests/data/landscape_grade_items_oracle.json`.
mod oracle_util;
use cc_civil::landscape_grade_items::*;
use cc_civil::tin::{ZPt, build_surface};
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn sm(v: &[Value]) -> Value {
    let s = |k: &str| v.iter().map(|p| p[k].as_f64().unwrap_or(0.0)).sum::<f64>();
    json!({ "n": v.len(), "sx": s("x"), "sy": s("y"), "sz": s("z") })
}
fn summary(p: &Value) -> Value {
    let region = if p["region"].is_null() { Value::Null } else { sm(&list(&p["region"])) };
    let breaklines: Vec<Value> = list(&p["breaklines"])
        .iter()
        .map(|b| {
            let mut o = sm(&list(&b["pts"]));
            o["name"] = b["name"].clone();
            o
        })
        .collect();
    let info = if p["info"].is_null() {
        Value::Null
    } else {
        let i = &p["info"];
        let g = |k: &str| i.get(k).filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null);
        json!({ "kind": g("kind"), "z": g("z"), "z0": g("z0"), "poly": i.get("poly").and_then(Value::as_array).map(Vec::len) })
    };
    json!({ "problems": list(&p["problems"]).len(), "region": region, "points": sm(&list(&p["points"])), "breaklines": breaklines, "info": info })
}

#[test]
fn grade_items_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/landscape_grade_items_oracle.json")).unwrap_or(Value::Null);
    let pts: Vec<ZPt> = list(&o["pts"])
        .iter()
        .map(|p| ZPt { x: p["x"].as_f64().unwrap_or(f64::NAN), y: p["y"].as_f64().unwrap_or(f64::NAN), z: p["z"].as_f64() })
        .collect();
    let Some(surface) = build_surface(&pts, &[], None, 0.0).surface else { panic!("no surface") };
    let cases = list(&o["cases"]);
    assert!(cases.len() >= 10);
    for c in cases {
        let units = c["units"].as_str().unwrap_or("ft");
        let mut ls = o["ls"].clone();
        if c["ls"].is_null() && c.get("ls").is_some() {
            let got = grade_items(None, units, None);
            assert_eq!(list(&c["items"]).len(), got.len());
            continue;
        }
        if c.get("ls").is_some() {
            ls = json!({});
            let got: Vec<Value> = grade_items(Some(&ls), units, None).iter().map(|i| i.id.clone()).collect();
            assert_eq!(c["items"], json!(got));
            continue;
        }
        if c["stack"] != json!("$undefined") {
            ls["stack"] = c["stack"].clone();
        }
        let items = grade_items(Some(&ls), units, None);
        let want = list(&c["items"]);
        let ids: Vec<Value> = items.iter().map(|i| i.id.clone()).collect();
        let want_ids: Vec<Value> = want.iter().map(|w| w["id"].clone()).collect();
        assert_eq!(want_ids, ids, "order {} {}", units, c["stack"]);
        for (w, i) in want.iter().zip(&items) {
            assert_eq!(w["kind"], json!(i.kind), "kind");
            assert_eq!(w["name"], i.name, "name");
            let got = summary(&(i.patch)(&surface));
            assert_same(&w["patch"], &got, &format!("{} {} {}", units, c["stack"], w["id"]));
        }
    }
}
