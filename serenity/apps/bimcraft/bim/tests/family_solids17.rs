//! family-model.js 0.17.0 `evaluateFamily` on the solids of points (spans, panels), lofts, thin forms and voids, with arrays, nested families and
//! Boolean trees beside them (family_model::evaluate_family). Expected values come from the JavaScript, in data/family_solids17_oracle.json:
//!   node tests/family_solids17_oracle.mjs tests/data/family_solids17_oracle.json <bimcraft-0.17.0 release folder>
use std::collections::HashMap;

use cc_bim::family_model::{EvalCtx, Family, eval_result_json, evaluate_family, read_family};
use serde_json::{Map, Value as J};

fn close(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Number(p), J::Number(q)) => {
            let (p, q) = (p.as_f64().unwrap_or(f64::NAN), q.as_f64().unwrap_or(f64::NAN));
            (p - q).abs() <= 1e-7 * p.abs().max(q.abs()).max(1.0)
        }
        (J::Array(p), J::Array(q)) => p.len() == q.len() && p.iter().zip(q).all(|(a, b)| close(a, b)),
        (J::Object(p), J::Object(q)) => p.len() == q.len() && p.iter().all(|(k, v)| q.get(k).is_some_and(|w| close(v, w))),
        _ => a == b,
    }
}

#[test]
fn evaluate_family_builds_the_0_17_solids_like_the_javascript() {
    let o: J = serde_json::from_str(include_str!("data/family_solids17_oracle.json")).expect("oracle json");
    let cases = o["cases"].as_array().expect("cases");
    assert!(cases.len() > 100);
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
        let mut kids: HashMap<String, Family> = HashMap::new();
        if let Some(m) = c["ctx"]["resolve"].as_object() {
            for (k, v) in m {
                if let Some(f) = read_family(v).family {
                    kids.insert(k.clone(), f);
                }
            }
        }
        let resolver = |k: &str| kids.get(k).cloned();
        let ctx = EvalCtx {
            wall_thickness: c["ctx"]["wallThickness"].as_f64(),
            points: c["ctx"].get("points").cloned(),
            flip: c["ctx"]["flip"].as_bool().unwrap_or(false),
            detail: c["ctx"]["detail"].as_str().map(|d| cc_bim::family_model::Detail::Named(d.to_string())),
            resolve: if c["ctx"].get("resolve").is_some() { Some(&resolver as &dyn Fn(&str) -> Option<Family>) } else { None },
            ..EvalCtx::default()
        };
        let got = evaluate_family(&fam, Some(&values), &ctx);
        if got.is_ok() {
            evaluated += 1;
        }
        let mut shown = eval_result_json(&got);
        if let (Ok(ev), Some(m)) = (&got, shown.as_object_mut()) {
            m.insert("notes".into(), J::Array(ev.notes.clone()));
        }
        let want = &c["out"];
        if !close(&shown, want) {
            let (s, w) = (shown.to_string(), want.to_string());
            bad.push(format!("{name}:\n  rust {}\n  js   {}", &s[..s.len().min(1500)], &w[..w.len().min(1500)]));
        }
    }
    assert!(evaluated > 70, "{evaluated}");
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// A solid with sketch relations or guide lines needs the 0.17 constraint solver (gsolve.js: arcs as variables, equal spacing, locked
/// relations), which the Rust gcons crate does not carry yet: this port's own marker says so instead of drawing the unsolved profile.
#[test]
fn a_sketch_with_relations_answers_the_marker_until_the_solver_is_ported() {
    let recipe: J = serde_json::from_str(
        r#"{"format":"cadcraft-family","version":1,"key":"fam-test","name":"Test","kind":"generic","host":"none","params":[{"key":"W","kind":"length","value":600}],
        "solids":[{"id":"s1","op":"extrude","style":"solid","plane":"xy","at":"0","profile":[["0","0"],["W","0"],["W","100"],["0","100"]],"depth":"100",
        "guides":[[0,0,100,0]],"cons":[{"id":"c1","t":"dist","r":["v1","v2"],"val":"W/2"}]}],"booleans":[]}"#,
    )
    .expect("json");
    let fam = read_family(&recipe).family.expect("reads");
    let got = evaluate_family(&fam, None, &EvalCtx::default());
    assert_eq!(got.err().map(|e| e.key), Some("fam.err.eval17".to_string()));
}
