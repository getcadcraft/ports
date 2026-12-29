//! site-sources.js (0.17.0) against the module run under Node: the registry (`KINDS`, the field-name tables, the 19 sources), `guessKind`,
//! `mapFeature`, `lonLatBox`, `siteAt`, `siteRows` and `contextItems` on made-up layers in the shapes the readers return.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs ss_oracle.mjs > ../data/site_sources_oracle.json` from `tests/oracle_js_w4_v4`.
mod oracle_util;
use cc_civil::site_sources::{
    LayerIn, SiteOpts, context_items, guess_kind, kinds, lon_lat_box, map_feature, names, site_at, site_rows, sources,
};
use oracle_util::assert_same;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/site_sources_oracle.json")).unwrap_or(Value::Null)
}
fn layers(v: &Value) -> Vec<LayerIn> {
    v.as_array().cloned().unwrap_or_default().iter().map(LayerIn::from_json).collect()
}

#[test]
fn the_registry_is_the_javascripts() {
    let o = oracle();
    assert_same(&o["kinds"], &json!(kinds()), "KINDS");
    assert_same(&o["names"], &names(), "NAMES");
    assert_same(&o["sources"], &Value::Array(sources()), "SOURCES");
}

#[test]
fn guess_and_map_and_box_match() {
    let o = oracle();
    for c in o["guess"].as_array().cloned().unwrap_or_default() {
        let l = LayerIn::from_json(&json!({ "layer": c["layer"] }));
        let got = guess_kind(&l.layer).map_or(Value::Null, |(k, s)| json!({ "kind": k, "score": s }));
        assert_same(&c["out"], &got, &format!("guessKind {}", c["name"]));
    }
    for c in o["maps"].as_array().cloned().unwrap_or_default() {
        let over = c["over"].as_object().cloned().unwrap_or_default();
        let got = Value::Object(map_feature(c["kind"].as_str().unwrap_or(""), c["props"].as_object(), &over));
        assert_same(&c["out"], &got, &format!("mapFeature {} {}", c["kind"], c["props"]));
    }
    for c in o["boxes"].as_array().cloned().unwrap_or_default() {
        let b = lon_lat_box(c["lat"].as_f64().unwrap_or(0.0), c["lon"].as_f64().unwrap_or(0.0), c["r"].as_f64().unwrap_or(0.0));
        assert_same(&c["out"], &json!({ "minX": b.0, "minY": b.1, "maxX": b.2, "maxY": b.3 }), "lonLatBox");
    }
    let _ = Map::new();
}

#[test]
fn site_at_rows_and_context_match() {
    let o = oracle();
    for c in o["sites"].as_array().cloned().unwrap_or_default() {
        let op = &c["opts"];
        let mut so = SiteOpts::new(op["x"].as_f64().unwrap_or(0.0), op["y"].as_f64().unwrap_or(0.0));
        if let Some(r) = op["radius"].as_f64() {
            so.radius = r;
        }
        if let Some(g) = op["grid"].as_u64() {
            so.grid = g as usize;
        }
        so.geographic = op["geographic"].as_bool() == Some(true);
        let site = site_at(&layers(&c["layers"]), &so);
        let name = c["name"].as_str().unwrap_or("?");
        assert_same(&c["site"], &site, &format!("siteAt {name}"));
        assert_same(&c["rows"], &Value::Array(site_rows(&site)), &format!("siteRows {name}"));
    }
    for c in o["ctx"].as_array().cloned().unwrap_or_default() {
        assert_same(&c["out"], &Value::Array(context_items(&layers(&c["layers"]))), &format!("contextItems {}", c["name"]));
    }
}
