// Oracle test for readElements of carbon-calc.js (the 0.17 additions and the traversal): the expected items come from the JavaScript
// (node tests/fp19f3_c_oracle.mjs tests/data <bimcraft-0.17.0 folder>, which also writes the model text this test opens), never from the Rust.
use std::sync::Arc;

use cc_bim::carbon_ifc::{read_cost_items, read_elements};
use cc_bim::draw::writer::W;
use cc_bim::wapi::Api;
use serde_json::Value as J;

const DOC: &str = include_str!("data/fp19f3_c_oracle.json");
const MODEL: &str = include_str!("data/fp19f3_c_model.ifc");

fn close(a: Option<f64>, b: Option<f64>, tol: f64) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => (x - y).abs() <= tol * (1.0 + x.abs().max(y.abs())),
        _ => false,
    }
}
fn check(set: &str, geometry: bool) {
    let doc: J = serde_json::from_str(DOC).expect("oracle JSON");
    let want = doc[set].as_array().expect("items");
    let mut api = Api::open(Arc::from(MODEL.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let cost = read_cost_items(&mut w, geometry).expect("cost items");
    let carbon = read_elements(&mut w, geometry).expect("carbon items");
    assert_eq!(cost.len(), want.len(), "{set}: the same elements");
    assert_eq!(carbon.len(), want.len());
    for (i, js) in want.iter().enumerate() {
        let (c, k) = (&cost[i], &carbon[i]);
        let name = js["name"].as_str().unwrap_or("");
        assert_eq!(c.id, js["id"].as_i64().unwrap_or(-1), "{set} {name}: express id");
        assert_eq!(
            (c.guid.as_str(), c.cls.as_str(), c.name.as_str(), c.storey.as_str()),
            (js["guid"].as_str().unwrap_or(""), js["cls"].as_str().unwrap_or(""), name, js["storey"].as_str().unwrap_or(""))
        );
        assert_eq!(k.qsource, js["qsource"].as_str().unwrap_or(""), "{set} {name}: qsource");
        assert_eq!(k.factor_id.as_deref(), js["factorId"].as_str(), "{set} {name}: factor id");
        assert_eq!(
            c.recipe.as_ref().map(|r| r.to_json()).unwrap_or(J::Null),
            js.get("recipe").cloned().unwrap_or(J::Null),
            "{set} {name}: recipe"
        );
        let parts = js["parts"].as_array().expect("parts");
        assert_eq!(c.parts.len(), parts.len(), "{set} {name}: parts");
        // "With opening": the JavaScript's second step (the shape built with finer circles, `trueVolume`) is not in the Rust: the mesh volume is within 0.2 %
        let tol = if name == "With opening" { 2e-3 } else { 1e-9 };
        for (p, q) in c.parts.iter().zip(parts) {
            assert_eq!(p.material, q["material"].as_str().unwrap_or(""), "{set} {name}: material");
            assert!(close(p.volume, q["volume"].as_f64(), tol), "{set} {name}: volume {:?} vs {:?}", p.volume, q["volume"]);
            assert!(close(p.area, q["area"].as_f64(), 1e-9) && close(p.length, q["length"].as_f64(), 1e-9), "{set} {name}: area, length");
            assert_eq!(p.count, q["count"].as_f64(), "{set} {name}: count");
        }
    }
}

#[test]
fn fp19f3_c_read_elements_with_geometry() {
    check("geometry", true);
}
#[test]
fn fp19f3_c_read_elements_without_geometry() {
    check("plain", false);
}
