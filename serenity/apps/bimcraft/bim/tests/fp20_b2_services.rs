//! services-view.js (isServiceClass, standardColor, readServices, levelsOf, hexOf): expected values come from the JavaScript
//! (BimCraft 0.17.0), recorded in data/fp20_b2_services_oracle.json by:
//!   node tests/fp20_b2_services_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashMap;

use cc_bim::services_view as sv;
use common_e::{close, load, open};
use serde_json::{Value as J, json};

fn rec(r: &sv::SystemRec) -> J {
    json!({"id": r.id, "name": r.name, "color": r.color, "custom": r.custom, "order": r.order})
}

#[test]
fn read_services_on_models() {
    let d = load("fp20_b2_services_oracle.json");
    for c in d["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let api = open(c["text"].as_str().unwrap().to_string());
        let class_of: Vec<(f64, String)> =
            c["classOf"].as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_str().unwrap().to_string())).collect();
        let kb = c["keyBase"].as_f64().unwrap();
        let trades: Option<HashMap<u64, String>> = c["trades"].as_array().map(|l| {
            l.iter()
                .filter(|p| p[0].is_number())
                .map(|p| (cc_io_ifc::model::id_key(p[0].as_f64().unwrap()), p[1].as_str().unwrap().to_string()))
                .collect()
        });
        let got = sv::read_services(&api, &class_of, kb, trades.as_ref());
        match (&got, c["threw"].as_str()) {
            (Err(sv::ServicesErr::Prototype), Some(_)) => continue,
            (Err(e), None) => panic!("{name}: Rust refused {e:?}"),
            (Ok(_), Some(t)) => panic!("{name}: the JavaScript threw {t}"),
            (Ok(r), None) => {
                let items: Vec<J> = r.items.iter().map(|(k, s)| json!([k, s.as_ref().map_or(J::Null, rec)])).collect();
                close(&J::Array(items), &c["items"], &format!("{name}.items"));
                close(&J::Array(r.systems.iter().map(rec).collect()), &c["systems"], &format!("{name}.systems"));
            }
        }
    }
}

#[test]
fn colours_and_classes() {
    let d = load("fp20_b2_services_oracle.json");
    let mut n = 0;
    for c in d["colors"].as_array().unwrap() {
        let got = sv::standard_color(c[0].as_str(), c[1].as_str(), c[2].as_str());
        match (got, c[3].as_str()) {
            (Err(_), Some("THROW")) => {}
            (Ok(g), want) if want != Some("THROW") => assert_eq!(g.as_deref(), want, "{c}"),
            (g, w) => panic!("{c}: {g:?} vs {w:?}"),
        }
        n += 1;
    }
    assert!(n > 300);
    for c in d["isSvc"].as_array().unwrap() {
        assert_eq!(sv::is_service_class(c[0].as_str().unwrap_or("")), c[1].as_bool().unwrap(), "{c}");
    }
    for h in d["hex"].as_array().unwrap() {
        let v: Vec<f64> = h[0].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        assert_eq!(sv::hex_of([v[0], v[1], v[2]]), h[1].as_str().unwrap());
    }
}

#[test]
fn levels() {
    let d = load("fp20_b2_services_oracle.json");
    let models: Vec<sv::ModelStoreys> = d["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| sv::ModelStoreys {
            mi: m["mi"].as_f64().unwrap(),
            unit: m["unit"].as_f64(),
            z: m["z"].as_f64(),
            storeys: m["storeys"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| sv::Storey {
                    id: s["id"].as_f64().unwrap(),
                    name: s["name"].as_str().unwrap().to_string(),
                    elevation: s["elevation"].as_f64(),
                    guid: s["guid"].as_str().map(str::to_string),
                })
                .collect(),
        })
        .collect();
    let got: Vec<J> = sv::levels_of(&models)
        .iter()
        .map(|l| {
            json!({"z": l.z, "name": l.name, "list": l.list.iter().map(|s| json!({"mi": s.mi, "id": s.id, "name": s.name, "guid": s.guid, "z": s.z})).collect::<Vec<_>>()})
        })
        .collect();
    close(&J::Array(got), &d["levels"], "levelsOf");
}
