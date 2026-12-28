//! docx_place.rs (docx-place.js `defaultWidth`, 0.17.0) against the JavaScript: `tests/data/docx_place_oracle.json` came from
//! `node docx_place_oracle.mjs <0.17.0 app dir> > data/docx_place_oracle.json`.

use cc_io_cad::docx_place::{default_width, to_precision_number};
use serde_json::Value;

#[test]
fn default_width_matches() {
    let w: Value = serde_json::from_str(include_str!("data/docx_place_oracle.json")).unwrap();
    for c in w["cases"].as_array().unwrap() {
        let f = |k: &str| c[k].as_f64().unwrap();
        let got = default_width(f("w"), f("bp"), f("h"));
        let want = f("r");
        assert!((got - want).abs() <= 1e-9 * want.abs().max(1.0), "{c}: {got}");
        assert_eq!(got.to_bits(), want.to_bits(), "{c}: bits");
    }
    for c in w["ties"].as_array().unwrap() {
        let (x, r) = (c["x"].as_f64().unwrap(), c["r"].as_f64().unwrap());
        assert_eq!(to_precision_number(x, 4).to_bits(), r.to_bits(), "toPrecision(4) of {x}");
    }
}
