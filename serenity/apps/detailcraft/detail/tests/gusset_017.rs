//! buildGusset of 0.17.0 (an angle, a flat or a tube on a gusset, a tube with a plate in its end bolted to the gusset or to a plate of the model, a base plate
//! under the support, members across the joint) against the JS run under node. Oracle data: tests/data/gusset_017_oracle.json, made with
//! `node --import ./reg.mjs o_conn17.mjs conn_017_oracle.json gusset_017_oracle.json` (the second file takes the cases named gu ...; see tests/conn_017.rs).

#[path = "common/built.rs"]
mod built;

use cc_detail::build::build_017;
use cc_detail::model::read_model_json;
use serde_json::Value;

#[test]
fn gussets_say_what_the_js_says() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/gusset_017_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert!(cases.len() >= 20, "{}", cases.len());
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
