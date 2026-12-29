//! landscape/sheets.js (0.17.0) against the module run under Node, on CivilCraft's own plot.js.
//! Oracle: `node --import <stub for delaunator and robust-predicates> scratch/ls_oracle.mjs > tests/data/landscape_sheets_oracle.json`
//! (planting, grading and irrigation plans, the details sheets, worksheet tables over several sheets; the words are the catalog keys,
//! as under Node no catalog is loaded; the plants' symbols are what plants.js `symbolPlan` draws; the date line is left out).
use cc_civil::i18n::F;
use cc_io_civil::landscape_sheets::*;
use cc_io_civil::plot::{Ext, Scale, Sheet};
use serde_json::{Value, json};
use std::collections::HashMap;

#[path = "../../civil/tests/oracle_util/mod.rs"]
mod oracle_util;
use oracle_util::assert_same;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landscape_sheets_oracle.json")).unwrap_or(Value::Null)
}
struct Env(HashMap<String, Vec<Value>>);
impl LegendEnv for Env {
    fn plant_symbol(&self, key: &str) -> Option<Vec<Value>> {
        self.0.get(key).cloned()
    }
}
fn words(k: &str, _: &[(&str, F)]) -> String {
    k.to_string()
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}
fn sheet_json(s: &Sheet) -> Value {
    use cc_civil::js::J;
    let j = s.j();
    json!({ "w": j["w"], "h": j["h"], "name": j["name"], "clip": j["clip"], "strokes": j["strokes"], "texts": j["texts"], "points": j["points"], "chrome": j["chrome"], "chromeTexts": j["chromeTexts"] })
}

#[test]
fn the_landscape_sheets_match_the_javascript() {
    let o = oracle();
    let env = Env(o["sym"]
        .as_object()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|(k, v)| (k, v.as_array().cloned().unwrap_or_default()))
        .collect());
    let items: Vec<Value> = o["scene"]["items"].as_array().cloned().unwrap_or_default();
    let layers: Vec<String> =
        o["scene"]["layers"].as_array().cloned().unwrap_or_default().iter().map(|l| l["name"].as_str().unwrap_or("").to_string()).collect();
    let lvl = |v: f64| cc_civil::js::to_fixed(v, 2);
    let thick = |v: f64| cc_civil::js::to_fixed(v, 3);
    let len = |v: f64| format!("{} m", cc_civil::js::to_fixed(v, 1));
    let flow = |v: f64| format!("{} L/s", cc_civil::js::to_fixed(v, 2));
    let press = |v: f64| format!("{} kPa", cc_civil::js::to_fixed(v, 0));
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 11);
    for c in &cases {
        let q = &c["o"];
        let ext = &q["extents"];
        let lo = LsOpts {
            kinds: q["kinds"].as_array().cloned().unwrap_or_default().iter().map(|k| k.as_str().unwrap_or("").to_string()).collect(),
            extents: Ext { min_x: f(ext, "minX"), min_y: f(ext, "minY"), max_x: f(ext, "maxX"), max_y: f(ext, "maxY") },
            paper: q["paper"].as_str().unwrap_or("").to_string(),
            landscape: q["landscape"].as_bool().unwrap_or(false),
            scale: Scale { label: q["scale"]["label"].as_str().unwrap_or("").to_string(), mm_per_unit: f(&q["scale"], "mmPerUnit") },
            units: q["units"].as_str().unwrap_or("").to_string(),
            title: q["title"].as_str().unwrap_or("").to_string(),
            notes: q["notes"].as_array().cloned().unwrap_or_default().iter().map(|k| k.as_str().unwrap_or("").to_string()).collect(),
            plants: q["plants"].clone(),
            irrigation: q["irrigation"].clone(),
            details: q["details"].clone(),
            worksheets: q["worksheets"].as_array().cloned().unwrap_or_default(),
            section_sheets: Vec::new(),
            fmt: Fmt { len: &len, flow: &flow, press: &press, lvl: &lvl, thick: &thick },
            made_ms: 0.0,
        };
        let got = landscape_sheets(&items, &layers, &lo, &env, &words);
        let want = c["sheets"].as_array().cloned().unwrap_or_default();
        let name = c["name"].as_str().unwrap_or("?");
        assert_eq!(want.len(), got.len(), "{name}: sheets");
        for (i, (w, g)) in want.iter().zip(&got).enumerate() {
            let mut g = sheet_json(g);
            let mut w = w.clone();
            // the date line and the scale line come from the plot.js catalog (a key under Node): left out; the details and worksheet sheets
            // replace the scale line themselves
            let plan = matches!(w["name"].as_str(), Some("ls.sh.title.planting" | "ls.sh.title.grading" | "ls.sh.title.irrigation"));
            for v in [&mut w, &mut g] {
                if let Some(t) = v["chromeTexts"].as_array_mut() {
                    if let Some(x) = t.get_mut(2) {
                        x["text"] = Value::Null;
                    }
                    if plan && let Some(x) = t.get_mut(1) {
                        x["text"] = Value::Null;
                    }
                }
            }
            assert_same(&w, &g, &format!("{name} sheet {i}"));
        }
    }
}
