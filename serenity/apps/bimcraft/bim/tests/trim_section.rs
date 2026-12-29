//! trim-section.js 0.17.0 (draw/trim_section.rs): cutLoops, trimHatch, hatchLoops, trimSection and sectionTrims (with a free Solid taking the hatched
//! cut) against the JavaScript. Expected values come from the JavaScript in data/trim_section_oracle.json:
//!   node tests/trim_section_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder> <manifold-3d folder>
mod common_e;
use cc_bim::draw::solids_model::TrimItem;
use cc_bim::draw::trim_section as ts;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, open};
use serde_json::{Value as J, json};

fn tris(v: &J) -> Vec<[[f64; 3]; 3]> {
    v.as_array().unwrap().iter().map(|t| [0, 1, 2].map(|i| [0, 1, 2].map(|k| f(&t[i][k])))).collect()
}
fn loops(v: &J) -> Vec<Vec<[f64; 3]>> {
    v.as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(|p| [0, 1, 2].map(|k| f(&p[k]))).collect()).collect()
}
fn items(v: &J) -> Vec<TrimItem> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|t| TrimItem {
            key: f(&t["key"]),
            guid: t["guid"].as_str().unwrap().to_string(),
            kind: match t["kind"].as_str().unwrap() {
                "trim" => "trim",
                "beam" => "beam",
                "column" => "column",
                _ => "solid",
            },
            material: t["material"].as_str().unwrap().to_string(),
        })
        .collect()
}
fn items_json(l: &[TrimItem]) -> J {
    J::Array(l.iter().map(|t| json!({ "key": t.key, "guid": t.guid, "kind": t.kind, "material": t.material })).collect())
}

#[test]
fn trim_section_matches_the_javascript() {
    let d = load("trim_section_oracle.json");
    for c in d["loops"].as_array().unwrap() {
        let mesh = tris(&d["meshes"][c["name"].as_str().unwrap()]);
        let got = ts::cut_loops(&mesh, f(&c["z"]));
        close(&json!(got), &c["loops"], &format!("cutLoops {} {}", c["name"], c["z"]));
    }
    for c in d["hatch"].as_array().unwrap() {
        let h = ts::trim_hatch(c["m"].as_str().unwrap_or(""), c["k"].as_str().unwrap());
        close(&json!({ "pattern": h.pattern, "per": h.per }), &c["out"], &format!("trimHatch {} {}", c["m"], c["k"]));
    }
    for c in d["hl"].as_array().unwrap() {
        let ls = loops(&d["loopSets"][c["name"].as_str().unwrap()]);
        let got = ts::hatch_loops(&ls, c["pattern"].as_str().unwrap(), f(&c["k"]));
        close(&json!(got), &c["out"], &format!("hatchLoops {} {}", c["name"], c["pattern"]));
    }
    for (i, c) in d["ts"].as_array().unwrap().iter().enumerate() {
        let scale = c["opts"]["scale"].as_f64();
        let got = ts::trim_section(&c["view"], &items(&c["trims"]), scale);
        close(&got, &c["out"], &format!("trimSection {i}"));
    }
    let mut api = open(d["model"].as_str().unwrap().to_string());
    let mut w = W::new(&mut api).unwrap();
    close(&items_json(&ts::section_trims(&mut w, 1000.0).unwrap()), &d["trims"], "sectionTrims 1000");
    close(&items_json(&ts::section_trims(&mut w, 0.0).unwrap()), &d["trims0"], "sectionTrims 0");
}
