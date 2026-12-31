//! embed-protocol.js (embed_protocol.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/embed_protocol_oracle.json by:
//!   node tests/oracle_js/embed_protocol.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::embed_protocol::*;
use common_e::{close, load};
use serde_json::{Map, Value as J, json};

/// `{"__ids": n}` stands for a list of n short ids.
fn expand(v: &J) -> J {
    match v {
        J::Object(m) if m.contains_key("__ids") => {
            J::Array((0..m["__ids"].as_u64().unwrap()).map(|i| json!(format!("iiii{}", i % 10))).collect())
        }
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), expand(x))).collect()),
        J::Array(a) => J::Array(a.iter().map(expand).collect()),
        x => x.clone(),
    }
}

#[test]
fn origins_and_urls() {
    let d = load("embed_protocol_oracle.json");
    let mut checked = 0;
    for c in d["origins"].as_array().unwrap() {
        let url = c["url"].as_str().unwrap();
        let want = c["out"].as_str().unwrap();
        if !url.is_ascii() {
            // an internationalised host name becomes punycode in the browser; here it is refused
            assert_eq!(origin_of(url), "", "{url}");
            continue;
        }
        assert_eq!(origin_of(url), want, "originOf {url:?}");
        assert_eq!(url_allowed(url), c["allowed"].as_bool().unwrap(), "urlAllowed {url:?}");
        checked += 1;
    }
    assert!(checked > 60);
    for c in d["checkOrigin"].as_array().unwrap() {
        assert_eq!(check_origin(&c["origin"], &c["allowed"], c["own"].as_str().unwrap()), c["out"].as_bool().unwrap(), "checkOrigin {c}");
    }
    for c in d["cleanOrigins"].as_array().unwrap() {
        assert_eq!(json!(clean_origins(&c["list"])), c["out"], "cleanOrigins {c}");
    }
    for c in d["make"].as_array().unwrap() {
        let fields: Map<String, J> = c["fields"].as_object().cloned().unwrap_or_default();
        let id = if c["id"].is_null() { None } else { Some(c["id"].clone()) };
        let v = c["v"].as_u64().map_or(VERSION, |v| u32::try_from(v).unwrap());
        assert_eq!(make(c["type"].as_str().unwrap(), &fields, id, v), c["out"], "make {c}");
    }
    for c in d["urls"].as_array().unwrap() {
        assert_eq!(is_page_type(c["t"].as_str().unwrap()), c["isPageType"].as_bool().unwrap(), "isPageType {c}");
    }
    assert!(is_envelope(&json!({"cadcraft": "embed", "type": "x"})));
    assert!(!is_envelope(&json!({"cadcraft": "embed", "type": 5})));
    assert!(!ids_allowed(None));
}

#[test]
fn messages_and_the_contract() {
    let d = load("embed_protocol_oracle.json");
    let k = &d["consts"];
    assert_eq!(u64::from(VERSION), k["VERSION"].as_u64().unwrap());
    assert_eq!(MAX_BYTES, k["MAX_BYTES"].as_u64().unwrap());
    assert_eq!(json!(PAGE_TO_FRAME.iter().map(|p| p.0).collect::<Vec<_>>()), k["tableKeys"]);
    assert_eq!(json!(FRAME_TO_PAGE), k["frame"]);
    assert_eq!(json!(ERROR_CODES), k["errors"]);
    assert_eq!(json!(MODES), k["modes"]);
    assert_eq!(json!(SAVE_FORMATS), k["save"]);
    let (mut ok, mut bad) = (0, 0);
    for c in d["page"].as_array().unwrap() {
        let m = expand(&c["m"]);
        let r = check_page_message(&m, c["mode"].as_str().unwrap(), c["download"].as_bool().unwrap());
        if r.ok {
            ok += 1;
        } else {
            bad += 1;
        }
        if c["noopts"].as_bool().unwrap_or(false) {
            continue;
        }
        assert_eq!(
            r.json(),
            c["out"],
            "checkPageMessage {} {} {}",
            c["m"].to_string().chars().take(150).collect::<String>(),
            c["mode"],
            c["download"]
        );
    }
    assert!(ok > 60 && bad > 150);
    for c in d["frame"].as_array().unwrap() {
        assert_eq!(check_frame_message(&expand(&c["m"])).json(), c["out"], "checkFrameMessage {}", c["m"]);
    }
    assert_eq!(contract(), d["contract"]);
}
