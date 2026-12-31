//! family-model.js 0.17.0 `evaluateFamily` where it reads size tables (family_model::evaluate_family): a parameter read from a row (exact,
//! lower, higher, between, words, no row, a blank cell, a cycle), and formulas and hotspots that call `lookup()`. What it returns: the
//! values and texts, the notes of lookups that found no row, the hotspots, or the error.
//! Expected values come from the JavaScript, in data/family_eval17_oracle.json:
//!   node tests/family_eval17_oracle.mjs tests/data/family_eval17_oracle.json <bimcraft-0.17.0 release folder>
use cc_bim::family_model::{EvalCtx, evaluate_family, read_family};
use serde_json::{Map, Value as J};

fn close(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Number(p), J::Number(q)) => {
            let (p, q) = (p.as_f64().unwrap_or(f64::NAN), q.as_f64().unwrap_or(f64::NAN));
            (p - q).abs() <= 1e-9 * p.abs().max(q.abs()).max(1.0)
        }
        (J::Array(p), J::Array(q)) => p.len() == q.len() && p.iter().zip(q).all(|(a, b)| close(a, b)),
        (J::Object(p), J::Object(q)) => p.len() == q.len() && p.iter().all(|(k, v)| q.get(k).is_some_and(|w| close(v, w))),
        _ => a == b,
    }
}

#[test]
fn evaluate_family_reads_tables_like_the_javascript() {
    let o: J = serde_json::from_str(include_str!("data/family_eval17_oracle.json")).expect("oracle json");
    let cases = o["cases"].as_array().expect("cases");
    assert!(cases.len() > 70);
    let mut bad: Vec<String> = Vec::new();
    let mut evaluated = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap_or("?");
        let r = read_family(&c["recipe"]);
        if let Some(want) = c.get("readErrors") {
            assert!(!r.ok, "{name}");
            assert_eq!(r.to_json()["errors"], *want, "{name}");
            continue;
        }
        let fam = r.family.unwrap_or_else(|| panic!("{name}: the recipe reads"));
        let values: Map<String, J> = c["values"].as_object().cloned().unwrap_or_default();
        let ctx = EvalCtx { wall_thickness: c["ctx"]["wallThickness"].as_f64(), ..EvalCtx::default() };
        let got = evaluate_family(&fam, Some(&values), &ctx);
        let want = &c["out"];
        let shown = match &got {
            Ok(ev) => {
                evaluated += 1;
                let j = ev.to_json();
                let mut m = Map::new();
                m.insert("ok".into(), J::Bool(true));
                m.insert("values".into(), j["values"].clone());
                m.insert("texts".into(), j["texts"].clone());
                m.insert("notes".into(), J::Array(ev.notes.clone()));
                m.insert("hotspots".into(), j["hotspots"].clone());
                J::Object(m)
            }
            Err(e) => {
                let mut m = Map::new();
                m.insert("ok".into(), J::Bool(false));
                m.insert("error".into(), e.to_json());
                J::Object(m)
            }
        };
        if !close(&shown, want) {
            bad.push(format!("{name}:\n  rust {shown}\n  js   {want}"));
        }
    }
    assert!(evaluated > 60);
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
}
