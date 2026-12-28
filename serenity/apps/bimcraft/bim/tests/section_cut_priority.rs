//! section-cut-priority.js and the polygon cutters of walls/layerjoin.js (draw/section_cut_priority.rs). Expected values come from the
//! JavaScript (BimCraft 0.17.0), recorded in data/section_cut_priority_oracle.json by:
//!   node tests/section_cut_priority_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::{HashMap, HashSet};

use cc_bim::draw::m::V2;
use cc_bim::draw::section_cut_priority::*;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn v2(v: &J) -> V2 {
    [f(&v[0]), f(&v[1])]
}
fn ring(v: &J) -> Vec<V2> {
    v.as_array().unwrap().iter().map(v2).collect()
}
fn rings(v: &J) -> Vec<Vec<V2>> {
    v.as_array().unwrap().iter().map(ring).collect()
}
fn s(v: &J) -> Option<String> {
    v.as_str().map(str::to_string)
}
/// a number map; a value that is not a number stays in as NaN (the JS `num` refuses it)
fn nmap(v: &J) -> Option<HashMap<String, f64>> {
    v.as_object().map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_f64().unwrap_or(f64::NAN))).collect())
}
fn element(v: &J) -> Option<Element> {
    if v.is_null() {
        return None;
    }
    // a priority that is not a number is no priority at all
    Some(Element { key: s(&v["key"]), category: s(&v["category"]), type_key: s(&v["typeKey"]), priority: v["priority"].as_f64() })
}
fn face(v: &J) -> Face {
    Face {
        element: element(&v["element"]),
        category: s(&v["category"]),
        priority: v["priority"].as_f64(),
        type_key: s(&v["typeKey"]),
        loops: rings(&v["loops"]),
    }
}

#[test]
fn priorities_and_classes() {
    let d = load("section_cut_priority_oracle.json");
    for e in d["cp"].as_array().unwrap() {
        let el = element(&e["el"]);
        let (t, c) = (nmap(&e["types"]), nmap(&e["cats"]));
        let got = cut_priority(el.as_ref(), t.as_ref(), c.as_ref());
        close(&json!({ "ok": got }), &e["out"], &e.to_string());
    }
    for e in d["cls"].as_array().unwrap() {
        let got = category_of_class(e["cls"].as_str().unwrap_or(""));
        // the JS turns null / undefined into ''; a non-class word is 'other'
        assert_eq!(json!({ "ok": got }), e["out"], "{e}");
    }
}

#[test]
fn resolving_cuts() {
    let d = load("section_cut_priority_oracle.json");
    let mut cut_back = 0;
    for e in d["rc"].as_array().unwrap() {
        let faces: Vec<Face> = e["faces"].as_array().unwrap().iter().map(face).collect();
        let skip: Option<HashSet<String>> = e["skip"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect());
        let got = resolve_cuts(&faces, e["use"].as_bool().unwrap(), nmap(&e["types"]).as_ref(), nmap(&e["cats"]).as_ref(), skip.as_ref());
        let want: Vec<J> = e["out"]["ok"].as_array().unwrap().iter().map(|x| x["loops"].clone()).collect();
        let have: Vec<J> = got.iter().map(|g| json!(g.loops)).collect();
        close(&json!(have), &json!(want), &format!("{} {} {}", e["set"], e["use"], e["skip"]));
        if got.iter().zip(&faces).any(|(a, b)| a.loops != b.loops) {
            cut_back += 1;
        }
    }
    assert!(cut_back > 10, "{cut_back}");
    let mut changed = 0;
    for e in d["vc"].as_array().unwrap() {
        let cuts: Vec<ViewCut> = e["cuts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| ViewCut {
                key: s(&c["key"]).unwrap(),
                cls: s(&c["cls"]).unwrap(),
                type_key: s(&c["typeKey"]),
                loops: rings(&c["loops"]),
            })
            .collect();
        let p = &e["pr"];
        let pr = ViewPriorities {
            use_it: p["use"].as_bool().unwrap_or(true),
            own: nmap(&p["own"]).unwrap_or_default(),
            type_of: p["typeOf"]
                .as_object()
                .map(|o| o.iter().map(|(k, x)| (k.clone(), x.as_str().unwrap().to_string())).collect())
                .unwrap_or_default(),
            types: nmap(&p["types"]),
            cats: nmap(&p["cats"]),
            skip: p["skip"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect()),
        };
        let got = resolve_view_cuts(&cuts, &pr);
        let want: Vec<J> = e["out"]["ok"].as_array().unwrap().iter().map(|x| json!({ "key": x["key"], "loops": x["loops"] })).collect();
        let have: Vec<J> = got.iter().map(|g| json!({ "key": g.key, "loops": g.loops })).collect();
        close(&json!(have), &json!(want), &e.to_string());
        if got.iter().zip(&cuts).any(|(a, b)| a.loops != b.loops) {
            changed += 1;
        }
    }
    assert!(changed > 3, "{changed}");
}

#[test]
fn polygon_cutters() {
    let d = load("section_cut_priority_oracle.json");
    for e in d["sub"].as_array().unwrap() {
        let got = subtract_convex(&ring(&e["poly"]), &ring(&e["cut"]));
        close(&json!({ "ok": got }), &e["out"], &e.to_string());
    }
    for e in d["segs"].as_array().unwrap() {
        let sg = ring(&e["seg"]);
        let got = segment_outside([sg[0], sg[1]], &ring(&e["cut"]));
        close(&json!({ "ok": got }), &e["out"], &e.to_string());
    }
}
