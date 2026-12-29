//! tray.js (0.17.0) against the JS: `node tests/tray_oracle.mjs <partcraft-0.17.0>/app > tests/data/tray_oracle.json`; every case is replayed.
//! (`readTray` takes the hardware reader's size check as an argument: the oracle and this test use the same stand-in.)

mod common;

use cc_part::jv;
use cc_part::tray as tr;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/tray_oracle.json");

#[test]
fn tray_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let f = &c["f"];
        let got: Result<Value, String> = match op {
            "trayProblem" => Ok(tr::tray_problem(f).map_or(Value::Null, |(k, v)| if v.is_null() { json!([k]) } else { json!([k, v]) })),
            "trayShows" => Ok(Value::Object(
                tr::TRAY_NUMBERS.iter().chain(&["x"]).map(|k| ((*k).to_string(), Value::Bool(tr::tray_shows(f, k)))).collect(),
            )),
            "readTray" => {
                let num = |v: Option<&Value>| v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && (0.0..=1e4).contains(&x));
                let mut out = json!({});
                tr::read_tray(f, &mut out, &num).map(|()| out).ok_or_else(|| "need".to_string())
            }
            "isTraySource" => Ok(json!(tr::is_tray_source(f.get("g").filter(|g| g.as_str() != Some("$undefined"))))),
            "consts" => Ok(
                json!({"TRAY_NOTCHES": tr::TRAY_NOTCHES, "TRAY_CELLS_MAX": tr::TRAY_CELLS_MAX, "TRAY_DEFAULTS": tr::tray_defaults(), "TRAY_NUMBERS": tr::TRAY_NUMBERS,
                "TRAY_ZERO_OK": tr::TRAY_ZERO_OK, "TRAY_COUNTS": tr::TRAY_COUNTS}),
            ),
            "usesTray" => Ok(json!(tr::uses_tray(f))),
            other => Err(format!("unknown op {other}")),
        };
        // a refusal of the reader is the word "need" on both sides
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
