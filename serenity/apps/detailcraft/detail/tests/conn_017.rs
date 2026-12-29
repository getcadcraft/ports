//! connections.js of 0.17.0 (end plates with a haunch, grooves and split rows; shear tabs at a girder, flipped, lifted, slotted; clip angles; seated beams; moment
//! connections) against the JS run under node. Oracle data: tests/data/conn_017_oracle.json, made with
//! `node --import ./reg.mjs o_conn17.mjs conn_017_oracle.json` (o_conn17.mjs imports model.js and build.js of DetailCraft 0.17.0, builds each model after a
//! save and a load, and dumps the parts, holes, bolts, welds and problems; reg.mjs only stands in for the i18n module with one that says `key#fills`).

#[path = "common/built.rs"]
mod built;

use cc_detail::build::build_017;
use cc_detail::model::read_model_json;
use serde_json::Value;

#[test]
fn builds_say_what_the_js_says() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/conn_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert!(cases.len() >= 80, "{}", cases.len());
    let mut failures = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let Ok((state, _)) = read_model_json(c["text"].as_str().unwrap_or("")) else {
            failures.push(format!("{name}: read"));
            continue;
        };
        let b = match build_017(&state) {
            Ok(b) => b,
            Err(e) => {
                failures.push(format!("{name}: {e}"));
                continue;
            }
        };
        let (g, w) = (built::got(&b), built::want(c));
        for k in ["parts", "bolts", "welds", "problems"] {
            if let Err(e) = built::same(&g[k], &w[k], k) {
                failures.push(format!("{name}: {e} (Rust problems: {})", g["problems"]));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        cases.len(),
        failures.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
