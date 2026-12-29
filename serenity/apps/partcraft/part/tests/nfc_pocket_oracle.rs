//! nfc-pocket.js (0.17.0) against the JS: `node tests/nfc_pocket_oracle.mjs <partcraft-0.17.0>/app > tests/data/nfc_pocket_oracle.json`.
//! The oracle runs without a catalog, so its `t(key)` is the key and its word list holds the English words only; the Rust side is asked for the
//! keys it would use and for the same English-only word list. The values filled into the texts are checked by hand below, not by the oracle.

mod p1common;

use cc_part::jv;
use cc_part::nfc_pocket as p;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/nfc_pocket_oracle.json");
/// What `t('hardware.nfc.metal_words')` is with no catalog: the key, which has a dot and so adds no word.
const NO_OWN: &str = "hardware.nfc.metal_words";

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        Value::String(t) if t == "Inf" => jv::num(f64::INFINITY),
        Value::String(t) if t == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}

#[test]
fn nfc_pocket_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let c = &root["consts"];
    same(&c["NFC_SIZE_KEYS"], &json!(p::NFC_SIZE_KEYS), "NFC_SIZE_KEYS", &mut bad);
    same(&c["NFC_SHAPES"], &json!(p::NFC_SHAPES), "NFC_SHAPES", &mut bad);
    same(&c["NFC_KINDS"], &json!(p::NFC_KINDS), "NFC_KINDS", &mut bad);
    same(&c["NFC_FIELDS"], &json!(p::NFC_FIELDS), "NFC_FIELDS", &mut bad);
    same(&c["NFC_MAX_LAYERS"], &json!(p::NFC_MAX_LAYERS), "NFC_MAX_LAYERS", &mut bad);
    same(&c["NFC_DEFAULTS"], &p::nfc_defaults(), "NFC_DEFAULTS", &mut bad);
    for (k, want) in c["NFC_SIZES"].as_object().expect("sizes") {
        let got = p::nfc_size(k).map_or(Value::Null, |(s, d, t)| json!({"tagShape": s, "tagD": d, "tagT": t}));
        same(want, &got, &format!("NFC_SIZES.{k}"), &mut bad);
    }
    let mut done = 0;
    for (n, c) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&c["f"]);
        let got = match c["fn"].as_str().unwrap_or("") {
            "nfcProblem" => p::nfc_problem(&f).unwrap_or(Value::Null),
            "nfcGeometry" => p::nfc_geometry(&f).to_json(),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        done += 1;
        same(&c["out"], &got, &format!("#{n} {} {f}", c["fn"]), &mut bad);
    }
    assert!(done > 60, "only {done} calls compared");
    for c in root["pauses"].as_array().expect("pauses") {
        let (z, l) = (un(&c["z"]), c["layer"].as_f64().unwrap_or(f64::NAN));
        let z = jv::as_num(Some(&z)).unwrap_or(f64::NAN);
        same(&c["out"], &p::nfc_pause(z, l), &format!("nfcPause {z} {l}"), &mut bad);
    }
    for c in root["named"].as_array().expect("named") {
        let v = if c["name"].is_null() { None } else { Some(&c["name"]) };
        same(&c["out"], &json!(p::metal_named_with(v, NO_OWN)), &format!("metalNamed {}", c["name"]), &mut bad);
    }
    for c in root["material"].as_array().expect("material") {
        let v = if c["m"].is_null() { None } else { Some(&c["m"]) };
        same(&c["out"], &json!(p::metal_material_with(v, NO_OWN)), &format!("metalMaterial {}", c["m"]), &mut bad);
    }
    for c in root["words"].as_array().expect("words") {
        let keys: Vec<&str> = p::nfc_metal_parts(&c["i"]).iter().map(|x| x.0).collect();
        same(&c["out"], &json!(keys), &format!("nfcMetalWords {}", c["i"]), &mut bad);
    }
    for c in root["pw"].as_array().expect("pw") {
        same(&c["out"], &json!(p::nfc_pause_parts(&c["p"]).0), &format!("nfcPauseWords {}", c["p"]), &mut bad);
    }
    for c in root["uses"].as_array().expect("uses") {
        same(&c["out"], &json!(p::uses_nfc_pocket(&c["p"])), &format!("usesNfcPocket {}", c["p"]), &mut bad);
    }
    report("nfc-pocket", &bad);
}

/// The values the warning texts are filled with (written by hand from the JS: `mm` is `String(Math.round(v * 1000) / 1000)`).
#[test]
fn nfc_warning_values_are_rounded_to_a_thousandth() {
    let i = json!({"near": [{"name": "Magnet pocket (M1)", "gap": 3.14159}, {"name": "b", "gap": 4}], "material": "Steel", "min": 8.5});
    let parts = p::nfc_metal_parts(&i);
    let text = |k: &str, name: &str| parts.iter().find(|x| x.0 == k).and_then(|x| x.1.iter().find(|v| v.0 == name)).map(|v| v.1.text());
    assert_eq!(text("hardware.warn.nfc_metal", "gap").as_deref(), Some("3.142"));
    assert_eq!(text("hardware.warn.nfc_metal", "min").as_deref(), Some("8.5"));
    assert_eq!(text("hardware.warn.nfc_metal", "name").as_deref(), Some("Magnet pocket (M1)"));
    assert_eq!(text("hardware.warn.nfc_metal_more", "n").as_deref(), Some("1"));
    assert_eq!(text("hardware.warn.nfc_material", "material").as_deref(), Some("Steel"));
}
