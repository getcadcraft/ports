// Oracle test for the 0.17 parts of plan_annos that stand on dim_ends and anno_symbols: a symbol annotation (`annoGeometry`), `annoItems` with
// paper primitives and the project's dimension ends, `annoCurves` with the paper marks. Expected values come from the JavaScript
// (node tests/fp19f3_annosym_oracle.mjs tests/data/fp19f3_annosym_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::anno_heads::head_geometry;
use cc_bim::dim_ends::Active;
use cc_bim::family_model::read_family;
use cc_bim::family_symbol::SymItem;
use cc_bim::plan_annos as pa;
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp19f3_annosym_oracle.json");

#[test]
fn fp19f3_symbol_annotations_ends_and_paper_items_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let recipes = doc["recipes"].clone();
    let symbol = |key: &str, text: Option<&str>| -> Option<Vec<SymItem>> {
        let r = recipes.get(key)?;
        let fam = read_family(r).family?;
        let mut vals = Map::new();
        if let Some(t) = text {
            vals.insert("Text".into(), J::String(t.to_string()));
        }
        head_geometry(&fam, Some(&vals))
    };
    let ctx = json!({ "storey": 1, "levels": [{ "id": 1, "name": "Level 1", "elevation": 0 }], "walls": [], "openings": [], "columns": [], "grids": [] });
    let mut bad: Vec<String> = Vec::new();
    let mut ran = 0usize;
    for (i, c) in doc["cases"].as_array().expect("cases").iter().enumerate() {
        match c["fn"].as_str().unwrap_or("") {
            "annoGeometry" => {
                let o = &c["o"];
                let opts = pa::GeoOpts {
                    ratio: o["ratio"].as_f64().unwrap_or(f64::NAN),
                    units: o["units"].as_str().unwrap_or("mm"),
                    turn: o["turn"].as_f64().unwrap_or(if o.get("turn").is_some() { f64::NAN } else { 0.0 }),
                    ..pa::GeoOpts::default()
                };
                let got = pa::anno_geometry_sym(&c["rec"], &ctx, &opts, Some(&symbol)).unwrap_or(J::Null);
                if let Err(e) = fp19f_common::same(&got, &c["out"], &format!("annoGeometry#{i}")) {
                    bad.push(e);
                }
            }
            _ => {
                let mut a = Active::default();
                a.set_drawing(if c["ends"].is_null() { None } else { Some(&c["ends"]) });
                let ratio = c["ratio"].as_f64().unwrap_or(50.0);
                let lines = pa::anno_curves_with(&c["g"], ratio, a.ends());
                let got = J::Array(lines.iter().map(|l| J::Array(l.iter().map(|q| json!([q[0], q[1]])).collect())).collect());
                if let Err(e) = fp19f_common::same(&got, &c["out"], &format!("annoCurves#{i}")) {
                    bad.push(e);
                }
            }
        }
        ran += 1;
    }
    for (i, c) in doc["items"].as_array().expect("items").iter().enumerate() {
        let mut a = Active::default();
        a.set_drawing(if c["ends"].is_null() { None } else { Some(&c["ends"]) });
        let (sc, ox, oy, fl) = (
            c["sc"].as_f64().unwrap_or(1.0),
            c["ox"].as_f64().unwrap_or(0.0),
            c["oy"].as_f64().unwrap_or(0.0),
            c["fl"].as_f64().unwrap_or(1.0),
        );
        let prims: Vec<J> = c["prims"].as_array().cloned().unwrap_or_default();
        let o = pa::ItemOpts { paper: c["paper"].as_f64(), ends: a.ends().clone() };
        let got = J::Array(pa::anno_items_with(&prims, &|p| [p[0] * sc + ox, fl * p[1] * sc + oy], &o));
        if let Err(e) = fp19f_common::same(&got, &c["out"], &format!("annoItems#{i}")) {
            bad.push(e);
        }
        ran += 1;
    }
    assert!(bad.is_empty(), "{} of {ran} differ, first: {:?}", bad.len(), &bad[..bad.len().min(4)]);
    assert!(ran > 150, "ran {ran}");
}
