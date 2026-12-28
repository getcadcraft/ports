//! mtext_edit.rs (the pure half of mtext-edit.js, 0.17.0) against the JavaScript: `tests/data/mtext_edit_oracle.json` came from
//! `mtext_edit_oracle.mjs`.

use cc_cad_geom::mtext_edit::*;
use serde_json::Value;

fn style(v: Option<&Value>) -> RunStyle {
    let Some(v) = v else { return RunStyle::default() };
    let truthy = |k: &str| match v.get(k) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        _ => false,
    };
    RunStyle {
        font: v.get("font").and_then(Value::as_str).map(str::to_string),
        b: truthy("b"),
        i: truthy("i"),
        u: truthy("u"),
        k: truthy("k"),
        color: match v.get("color") {
            Some(Value::String(s)) => Some(RunColor::Hex(s.clone())),
            Some(Value::Object(o)) => o.get("aci").and_then(Value::as_f64).map(RunColor::Aci),
            _ => None,
        },
        rel: v.get("rel").and_then(Value::as_f64),
    }
}

#[test]
fn lead_and_align_match() {
    let w: Value = serde_json::from_str(include_str!("data/mtext_edit_oracle.json")).unwrap();
    for r in w["lead"].as_array().unwrap() {
        assert_eq!(lead_codes(r[0].as_str().unwrap()), r[1].as_str().unwrap(), "leadCodes {}", r[0]);
    }
    for r in w["align"].as_array().unwrap() {
        let m = r[0].as_str().unwrap_or("");
        assert_eq!(lead_align(m), r[1].as_str(), "leadAlign {}", r[0]);
        assert_eq!(drop_align(m), r[2].as_str().unwrap(), "dropAlign {}", r[0]);
    }
}

#[test]
fn runs_to_mtext_matches() {
    let w: Value = serde_json::from_str(include_str!("data/mtext_edit_oracle.json")).unwrap();
    for c in w["runs"].as_array().unwrap() {
        let runs: Vec<EditRun> = c["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                if r.get("para").is_some() {
                    EditRun::Para
                } else if let Some(s) = r.get("stack").and_then(Value::as_str) {
                    EditRun::Stack(s.to_string(), style(r.get("st")))
                } else {
                    EditRun::Text(r["text"].as_str().unwrap().to_string(), style(r.get("st")))
                }
            })
            .collect();
        let base = EditBase { font: c["base"]["font"].as_str().map(str::to_string), lead: c["base"]["lead"].as_str().map(str::to_string) };
        let got = runs_to_mtext(&runs, &base);
        assert_eq!(got.s, c["r"]["s"].as_str().unwrap(), "s {c}");
        assert_eq!(got.mt.as_deref(), c["r"]["mt"].as_str(), "mt {c}");
    }
}
