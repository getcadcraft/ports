// Oracle test for the model operations of anno_heads, anno_symbols and anno_symbols_ready (anno-heads.js, anno-symbols.js,
// anno-symbols-ready.js 0.17.0), run through `op`. Expected values come from the JavaScript run through the real `op` of model-ops.js
// (node tests/fp19f4_ops_oracle.mjs tests/data <bimcraft-0.17.0 folder>, which also writes the two model texts this test opens).
mod fp19f_common;
use std::sync::Arc;

use cc_bim::anno_heads as ah;
use cc_bim::anno_symbols as asy;
use cc_bim::anno_symbols_ready as ready;
use cc_bim::draw::wall_ops::{Ctx, PlainHost};
use cc_bim::draw::wall_write::Hooks;
use cc_bim::draw::writer::W;
use cc_bim::family_model::family_index;
use cc_bim::wapi::Api;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f4_ops_oracle.json");
const HEADS: &str = include_str!("data/fp19f3_heads_model.ifc");
const BASE: &str = include_str!("data/fp19f4_ops_base.ifc");

fn strs(v: &J) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}
fn pairs(v: &J) -> Vec<(String, String)> {
    v.as_array()
        .map(|a| a.iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default()
}
/// what the op returned, without the journal (a JavaScript writer detail)
fn plain(r: &J) -> J {
    let mut o = r.clone();
    if let Some(m) = o.as_object_mut() {
        m.remove("journal");
    }
    o
}

#[test]
fn fp19f4_head_and_view_symbol_ops_match_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(HEADS.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    let mut bad: Vec<String> = Vec::new();
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let a = &s["args"];
        let got: Result<J, String> = w
            .run(|w| match s["fn"].as_str().unwrap_or("") {
                "saveHeadType" => ah::save_head_type(w, &mut ctx, &a[0]),
                "removeHeadType" => ah::remove_head_type(w, &mut ctx, a[0].as_str().unwrap_or("")),
                "setHeadUse" => ah::set_head_use(w, &mut ctx, a[0].as_str().unwrap_or(""), &strs(&a[1]), a[2].as_str().unwrap_or("")),
                "gridUseChanged" => ah::grid_use_changed(w, &pairs(&a[0]["moves"]), &pairs(&a[0]["copies"]), &strs(&a[0]["drops"]))
                    .map(|()| json!({ "journal": {} })),
                "addViewSymbol" => asy::add_view_symbol(w, &mut ctx, &a[0]),
                "changeViewSymbol" => asy::change_view_symbol(w, &mut ctx, a[0].as_str().unwrap_or(""), &a[1]),
                "removeViewSymbol" => asy::remove_view_symbol(w, &mut ctx, a[0].as_str().unwrap_or("")),
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.push(format!("step#{i} {}: refused with {k}, JS {want}", s["fn"]));
                }
            }
            (Ok(v), None) => {
                if let Err(e) = fp19f_common::same(&plain(v), &plain(&s["out"]), &format!("step#{i}.out")) {
                    bad.push(e);
                }
            }
            (g, t) => bad.push(format!("step#{i} {}: Rust {g:?}, JS throws {t:?}", s["fn"])),
        }
        if let Err(e) = fp19f_common::same(&ah::read_head_data(&mut w), &s["state"]["data"], &format!("step#{i}.data")) {
            bad.push(e);
        }
        if let Err(e) =
            fp19f_common::same(&J::Array(asy::read_view_symbols(&mut w, None)), &s["state"]["symbols"], &format!("step#{i}.symbols"))
        {
            bad.push(e);
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn fp19f4_add_ready_matches_the_javascript() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
    let t = |k: &str| format!("T:{k}");
    let mut bad: Vec<String> = Vec::new();
    for (i, s) in doc["ready"].as_array().expect("ready").iter().enumerate() {
        let got = w.run(|w| ready::add_ready(w, &mut ctx, &strs(&s["keys"]), &t)).map(|(v, _)| v).map_err(|e| e.0);
        match got {
            Ok(v) => {
                if let Err(e) = fp19f_common::same(&plain(&v), &plain(&s["out"]), &format!("ready#{i}.out")) {
                    bad.push(e);
                }
            }
            Err(k) => bad.push(format!("ready#{i}: refused with {k}")),
        }
        let mut keys: Vec<String> = family_index(&mut w).expect("index").groups.iter().map(|(k, _)| k.clone()).collect();
        keys.sort();
        if json!(keys) != s["families"] {
            bad.push(format!("ready#{i}: families {keys:?} vs {}", s["families"]));
        }
        let mut present: Vec<String> = ready::ready_present(&mut w).expect("present").into_iter().collect();
        present.sort();
        if json!(present) != s["present"] {
            bad.push(format!("ready#{i}: present {present:?} vs {}", s["present"]));
        }
        // each family's name and symbol parts as the JavaScript read them back
        let idx = family_index(&mut w).expect("index");
        for (k, g) in &idx.groups {
            let want = &s["recipes"][k.as_str()];
            if g.fam.as_ref().map(|f| f.name.clone()) != want["name"].as_str().map(str::to_string) {
                bad.push(format!("ready#{i}: name of {k}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.join("\n"));
}
