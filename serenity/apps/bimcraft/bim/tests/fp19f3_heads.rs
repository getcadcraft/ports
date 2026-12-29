// Oracle test for anno_heads and anno_symbols (anno-heads.js, anno-symbols.js 0.17.0): head types and the head book, the families that are
// symbols, tag heads and heads, their geometry in paper mm, the head items and the symbols kept with views. Expected values come from the
// JavaScript (node tests/fp19f3_heads_oracle.mjs tests/data <bimcraft-0.17.0 folder>, which also writes the model text this test opens).
mod fp19f_common;
use std::sync::Arc;

use cc_bim::anno_heads as ah;
use cc_bim::anno_symbols as asy;
use cc_bim::draw::writer::W;
use cc_bim::family_symbol::SymItem;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f3_heads_oracle.json");
const MODEL: &str = include_str!("data/fp19f3_heads_model.ifc");

fn pairs(v: Vec<(String, String)>) -> J {
    J::Array(v.into_iter().map(|(k, n)| json!({ "key": k, "name": n })).collect())
}
fn style_json(s: Option<ah::HeadStyle>) -> J {
    match s {
        None => J::Null,
        Some(s) => {
            json!({ "name": s.name, "start": s.start.to_json(), "end": s.end.to_json(), "pattern": s.pattern, "color": s.color, "gap": s.gap })
        }
    }
}
fn geom_of(v: &J) -> Option<Vec<SymItem>> {
    if v.is_null() { None } else { Some(asy::geometry_of(Some(v))) }
}
fn p2(v: &J) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)]
}

#[test]
fn fp19f3_heads_and_symbols_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(MODEL.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut bad: Vec<String> = Vec::new();
    let mut chk = |got: J, want: &J, path: String| {
        if let Err(e) = fp19f_common::same(&got, want, &path) {
            bad.push(e);
        }
    };
    chk(
        json!({ "symbols": pairs(asy::symbol_families(&mut w).expect("families")), "tags": pairs(asy::tag_head_families(&mut w).expect("tags")),
            "heads": pairs(ah::head_families(&mut w).expect("heads")) }),
        &doc["families"],
        "families".into(),
    );
    let mut look = asy::SymbolLookup::new();
    let mut ran = 0usize;
    for (i, c) in doc["lookup"].as_array().expect("lookup").iter().enumerate() {
        let words = c["words"].as_str();
        let g = look.get(&mut w, c["key"].as_str().unwrap_or(""), words);
        let got = g.as_deref().map_or(J::Null, asy::geometry_json);
        chk(got, &c["geometry"], format!("lookup#{i} {}", c["key"]));
        ran += 1;
    }
    for (i, c) in doc["textOf"].as_array().expect("textOf").iter().enumerate() {
        let got = asy::symbol_text_of(&mut w, c[0].as_str().unwrap_or("")).expect("text").map_or(J::Null, J::String);
        chk(got, &c[1], format!("textOf#{i}"));
    }
    chk(ah::read_head_data(&mut w), &doc["data"], "data".into());
    let mut book = ah::HeadBook::read(&mut w);
    chk(J::Array(book.types.clone()), &doc["book"]["types"], "book.types".into());
    chk(book.used.clone(), &doc["book"]["use"], "book.use".into());
    for (i, c) in doc["book"]["grid"].as_array().expect("grid").iter().enumerate() {
        let got = style_json(book.grid(&mut w, c[0].as_str().unwrap_or("")));
        chk(got, &c[1], format!("book.grid#{i}"));
    }
    for (i, c) in doc["book"]["level"].as_array().expect("level").iter().enumerate() {
        let got = style_json(book.level(&mut w, c[0].as_str().unwrap_or("")));
        chk(got, &c[1], format!("book.level#{i}"));
    }
    for (i, c) in doc["book"]["section"].as_array().expect("section").iter().enumerate() {
        let got = style_json(book.section(&mut w, c[0].as_str().unwrap_or("")));
        chk(got, &c[1], format!("book.section#{i}"));
    }
    chk(J::Array(asy::read_view_symbols(&mut w, None)), &doc["viewSymbols"]["all"], "viewSymbols.all".into());
    chk(J::Array(asy::read_view_symbols(&mut w, Some("elevation:east"))), &doc["viewSymbols"]["east"], "viewSymbols.east".into());
    chk(J::Array(asy::read_view_symbols(&mut w, Some("section:nope"))), &doc["viewSymbols"]["none"], "viewSymbols.none".into());
    // the pure functions, over the geometry of the families
    let geom = |key: &str| -> Vec<SymItem> {
        doc["lookup"]
            .as_array()
            .and_then(|a| a.iter().find(|c| c["key"] == key && c["words"].is_null()))
            .and_then(|c| geom_of(&c["geometry"]))
            .unwrap_or_default()
    };
    let pure = &doc["pure"];
    for (i, c) in pure["turn"].as_array().expect("turn").iter().enumerate() {
        let d = c["deg"].as_f64().unwrap_or(match &c["deg"] {
            J::String(s) => s.parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        });
        let d = if c["deg"].is_null() && !c["deg"].is_f64() { 0.0 } else { d };
        chk(asy::geometry_json(&asy::turn_geometry(&geom(c["key"].as_str().unwrap_or("")), d)), &c["out"], format!("turn#{i}"));
    }
    for (i, c) in pure["scale"].as_array().expect("scale").iter().enumerate() {
        chk(
            asy::geometry_json(&asy::scale_geometry(&geom(c["key"].as_str().unwrap_or("")), c["k"].as_f64().unwrap_or(0.0))),
            &c["out"],
            format!("scale#{i}"),
        );
    }
    for (i, c) in pure["bounds"].as_array().expect("bounds").iter().enumerate() {
        let g = c["key"].as_str().map(&geom).unwrap_or_default();
        chk(json!(asy::geometry_bounds(&g)), &c["out"], format!("bounds#{i}"));
    }
    let fields = |i: u64| -> J {
        match i {
            0 => {
                json!({ "Mark": "D12", "Type": "Single  flush", "Size": "900 x 2100", "Info": "FD30\n", "Label": "L", "Width": 900, "Elevation": "+3.200", "Sheet": "A-101", "View": "Plan" })
            }
            1 => json!({}),
            _ => J::Null,
        }
    };
    for (i, c) in pure["fill"].as_array().expect("fill").iter().enumerate() {
        let f = fields(c["f"].as_u64().unwrap_or(1));
        chk(asy::geometry_json(&asy::fill_tag_fields(&geom(c["key"].as_str().unwrap_or("")), &f)), &c["out"], format!("fill#{i}"));
    }
    for (i, c) in pure["items"].as_array().expect("items").iter().enumerate() {
        let f = fields(c["f"].as_u64().unwrap_or(1));
        let got = ah::head_items(
            &geom(c["key"].as_str().unwrap_or("")),
            [100.0, -50.0],
            p2(&c["dir"]),
            &f,
            c["centered"] == true,
            c["color"].as_str().unwrap_or(""),
        );
        chk(J::Array(got), &c["out"], format!("items#{i}"));
    }
    for (i, c) in doc["tagWords"].as_array().expect("tagWords").iter().enumerate() {
        chk(
            asy::tag_words(&c["o"], c["info"].as_str().unwrap_or(""), c["unit"].as_str().unwrap_or("mm")),
            &c["out"],
            format!("tagWords#{i}"),
        );
    }
    for (i, c) in doc["gap"].as_array().expect("gap").iter().enumerate() {
        let g = ah::gap_segments(p2(&c["a"]), p2(&c["b"]), c["gap"].as_f64().unwrap_or(f64::NAN));
        chk(json!(g), &c["out"], format!("gap#{i}"));
    }
    for (i, c) in doc["labels"].as_array().expect("labels").iter().enumerate() {
        chk(json!(ah::fill_labels(c["s"].as_str().unwrap_or(""), &c["f"])), &c["out"], format!("labels#{i}"));
    }
    for (i, c) in doc["defaults"].as_array().expect("defaults").iter().enumerate() {
        chk(ah::default_type(["grid", "level", "section"][i]), c, format!("defaults#{i}"));
    }
    // the ready symbols
    let mut present: Vec<String> = cc_bim::anno_symbols_ready::ready_present(&mut w).expect("present").into_iter().collect();
    present.sort();
    chk(json!(present), &doc["ready"]["present"], "ready.present".into());
    let sets = cc_bim::anno_symbols_ready::ready_sets();
    let want_sets: Vec<J> = sets
        .iter()
        .map(|(k, t, syms)| json!([k, t, syms.iter().map(|s| json!([s.key, s.name_key, s.text_key])).collect::<Vec<_>>()]))
        .collect();
    chk(J::Array(want_sets), &doc["ready"]["sets"], "ready.sets".into());
    let recipes: Vec<J> = sets
        .iter()
        .flat_map(|(_, _, syms)| syms.iter())
        .map(|s| cc_bim::anno_symbols_ready::ready_recipe(s, &|k| format!("T:{k}")))
        .collect();
    chk(J::Array(recipes), &doc["ready"]["recipes"], "ready.recipes".into());
    assert!(bad.is_empty(), "{} differ, first: {:?}", bad.len(), &bad[..bad.len().min(5)]);
    assert!(ran >= 40);
}
