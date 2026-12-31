//! io/mesh-unit.js and the pure part of usd-up-mc.js of ModelCraft 0.17.0 against the JS run under Node: cleanUnit, unitFor (every kind and choice), perMeter, gltfUnit,
//! the unit words, cleanUp and usdUpFor. Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_meshunit.mjs tests/data/meshunit_017_oracle.json`.

use cc_io_m3d::meshunit::*;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

#[test]
fn units_and_up() {
    let o: Value = serde_json::from_str(include_str!("data/meshunit_017_oracle.json")).expect("oracle");
    assert_eq!(json!(UNIT_CHOICES), o["choices"]);
    assert_eq!(json!(USD_UP_SETTINGS), o["upSettings"]);
    for (table, want) in [(UNIT_TABLE.to_vec(), &o["table"]), (UNIT_WORD.to_vec(), &o["word"]), (UNIT_AMF.to_vec(), &o["amf"])] {
        let got: serde_json::Map<String, Value> = table.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        assert_eq!(&Value::Object(got), want);
    }
    let mut strings = 0;
    for c in list(&o["clean"]) {
        // a value that is not a string (undefined, null, a number) has no Rust form: the JS says auto for it
        if let Some(v) = c[0].as_str().filter(|v| *v != "@undef") {
            assert_eq!(clean_unit(v), s(&c[1]), "clean {v}");
            strings += 1;
        }
    }
    assert_eq!(strings, 9);
    for u in list(&o["unitFor"]) {
        assert_eq!(unit_for(s(&u[0]), s(&u[1])), s(&u[2]), "unitFor {u}");
    }
    for p in list(&o["perMeter"]) {
        assert_eq!(per_meter(s(&p[0])), p[1].as_f64().unwrap_or(f64::NAN), "perMeter {p}");
    }
    for g in list(&o["gltf"]) {
        assert_eq!(gltf_unit(s(&g[0])), s(&g[1]), "gltfUnit {g}");
    }
    for c in list(&o["cleanUp"]) {
        assert_eq!(clean_usd_up(s(&c[0])), s(&c[1]), "cleanUp {c}");
    }
    for u in list(&o["upFor"]) {
        assert_eq!(usd_up_for(s(&u[0]), s(&u[1])), s(&u[2]), "usdUpFor {u}");
    }
}
