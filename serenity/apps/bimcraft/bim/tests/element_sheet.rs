//! element-sheet.js 0.17.0 (draw/element_sheet.rs), the parts that need no view or sheet machinery: longSide, uprightDir, extents, viewLines,
//! axonElements, overallNotes, overallPlanDims, levelTurn, linePart, readElementSheets and onlySet against the JavaScript. Expected values come from
//! the JavaScript in data/element_sheet_oracle.json (made after data/cutters_sync_oracle.json, whose house it reads):
//!   node tests/element_sheet_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::element_sheet as es;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, open};
use serde_json::{Value as J, json};

fn n(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn v2(v: &J) -> [f64; 2] {
    [n(&v[0]), n(&v[1])]
}
fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(v2).collect()
}
fn els(v: &J) -> Vec<es::Elem> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| es::Elem {
            key: e["key"].as_str().unwrap_or("").to_string(),
            cls: e["cls"].as_str().unwrap_or("").to_string(),
            tris: e["tris"].as_array().unwrap().iter().map(n).collect(),
        })
        .collect()
}
fn ej(e: &es::Extent) -> J {
    json!({ "u0": e.u0, "u1": e.u1, "n0": e.n0, "n1": e.n1, "z0": e.z0, "z1": e.z1 })
}
fn fmt(v: f64) -> String {
    cc_bim::js::num_str(cc_bim::draw::m::round(v))
}

#[test]
fn element_sheet_matches_the_javascript() {
    let d = load("element_sheet_oracle.json");
    let c = &d["cases"];
    for x in c["long"].as_array().unwrap() {
        close(&json!(es::long_side(&pts(&x["pts"]))), &x["out"]["ok"], &format!("long {}", x["pts"]));
    }
    for x in c["upright"].as_array().unwrap() {
        close(&json!(es::upright_dir(v2(&x["u"]))), &x["out"], "upright");
    }
    for x in c["extents"].as_array().unwrap() {
        close(&ej(&es::extents(&els(&x["els"]), v2(&x["u"]))), &x["out"]["ok"], "extents");
    }
    for x in c["lines"].as_array().unwrap() {
        let e = es::extents(&els(&c["extents"][0]["els"]), v2(&x["u"]));
        close(&es::view_lines(&e, v2(&x["u"])), &x["out"]["ok"], "lines");
    }
    for x in c["dims"].as_array().unwrap() {
        close(
            &J::Array(es::overall_plan_dims(&els(&x["els"]), v2(&x["u"]), &fmt, x["chains"].as_bool().unwrap())),
            &x["out"]["ok"],
            "dims",
        );
    }
    for x in c["axon"].as_array().unwrap() {
        let (down, round) = if x["down"].is_null() { es::AXON_DEFAULTS } else { (n(&x["down"]), n(&x["round"])) };
        let got: Vec<J> =
            es::axon_elements(&els(&x["els"]), down, round).iter().map(|e| json!({ "key": e.key, "cls": e.cls, "tris": e.tris })).collect();
        close(&J::Array(got), &x["out"]["ok"], &format!("axon {} {}", x["down"], x["round"]));
    }
    for x in c["notes"].as_array().unwrap() {
        let b = x["b"].as_object().map(|o| [f(&o["x0"]), f(&o["y0"]), f(&o["x1"]), f(&o["y1"])]);
        close(&J::Array(es::overall_notes(b, &fmt)), &x["out"]["ok"], "notes");
    }
    for x in c["turn"].as_array().unwrap() {
        close(&json!(es::level_turn(v2(&x["u"]))), &x["out"], &format!("turn {}", x["u"]));
    }
    for x in c["part"].as_array().unwrap() {
        assert_eq!(es::line_part(x["n"].as_str().unwrap_or("")), x["out"].as_str().unwrap(), "part {}", x["n"]);
    }
    // the model
    let text = c["read"]["text"].as_str().unwrap().to_string();
    let mut api = open(text.clone());
    let mut w = W::new(&mut api).unwrap();
    let got: Vec<J> = es::read_element_sheets(&mut w).unwrap().iter().map(es::SheetRec::to_json).collect();
    close(&J::Array(got), &c["read"]["out"]["ok"], "read");
    for x in c["only"].as_array().unwrap() {
        let chosen: Vec<String> = x["chosen"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let (mut g, ids) = es::only_set(&mut w, &chosen).unwrap();
        g.sort();
        let mut ids: Vec<f64> = ids;
        ids.sort_by(|a, b| a.partial_cmp(b).unwrap());
        close(&json!({ "guids": g, "ids": ids }), &x["out"]["ok"], "only");
    }
}
