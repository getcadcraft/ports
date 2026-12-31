//! family-model.js 0.17.0 `readFamily` (family_model::read_family): versions 1 to 8, size tables and lookups, ranges, shared parameters,
//! points with spans and panels, lofts, thin forms, voids and sketches, on valid, mutated and hostile recipes: the result, the family as
//! written back and every error with its fill.
//! Expected values come from the JavaScript, in data/family_read17_oracle.json:
//!   node tests/family_read17_oracle.mjs tests/data/family_read17_oracle.json <bimcraft-0.17.0 release folder>
use cc_bim::family_model::read_family;
use serde_json::Value as J;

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
fn read_family_matches_the_javascript() {
    let o: J = serde_json::from_str(include_str!("data/family_read17_oracle.json")).expect("oracle json");
    let cases = o["cases"].as_array().expect("cases");
    assert!(cases.len() > 150);
    let mut bad: Vec<String> = Vec::new();
    for c in cases {
        let got = read_family(&c["in"]).to_json();
        if !close(&got, &c["out"]) {
            bad.push(format!("{}:\n  rust {}\n  js   {}", c["name"], got, c["out"]));
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
}
