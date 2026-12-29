//! isCallout, hidesClass and openingLabel of sheet-content-read.js (draw/sheet_content_read.rs). Expected values come from the
//! JavaScript (BimCraft 0.17.0), recorded in data/fp19b1_m_oracle.json by:
//!   node tests/fp19b1_m_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
use cc_bim::draw::sheet_content_read as sc;
use serde_json::Value as J;

const DOC: &str = include_str!("data/fp19b1_m_oracle.json");

fn s(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}

#[test]
fn fp19b1_sheet_check_rules_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    for c in doc["callout"].as_array().expect("callout") {
        // JS String(ref): null is "null", a number its digits, undefined "undefined"
        let r = match &c["ref"] {
            J::Null => "null".to_string(),
            J::Number(n) => n.to_string(),
            o => s(o),
        };
        let r = if r == "__undef" { "undefined".to_string() } else { r };
        assert_eq!(sc::is_callout(&r), c["out"].as_bool().unwrap_or(false), "callout {r:?}");
    }
    for c in doc["hides"].as_array().expect("hides") {
        let hidden: Vec<String> = c["hidden"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default();
        assert_eq!(sc::hides_class(&hidden, &s(&c["cls"])), c["out"].as_bool().unwrap_or(false), "hides {c}");
    }
    for c in doc["label"].as_array().expect("label") {
        let o = &c["o"];
        let got = sc::opening_label(&s(&o["mark"]), &s(&o["name"]), &s(&o["typeKey"]), &s(&o["kind"]));
        let want = s(&c["out"]);
        // The catalog the Rust side reads lacks shs.check.door and shs.check.window (the JavaScript's English: Door, Window): it answers the key.
        let key_only = want == "Door" || want == "Window";
        if key_only {
            assert_eq!(got, if want == "Door" { "shs.check.door" } else { "shs.check.window" }, "label {o}");
        } else {
            assert_eq!(got, want, "label {o}");
        }
    }
}
