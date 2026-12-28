//! res-roof.js edgeEntry / keepOverhangs / clipBandLocal (draw/roof_edges.rs). Expected values come from the JavaScript (BimCraft 0.17.0),
//! recorded in data/roof_edges_oracle.json by: node tests/roof_edges_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::roof::EdgeSet;
use cc_bim::draw::roof_edges::*;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn es(v: &J) -> Option<EdgeSet> {
    if v.is_null() {
        return None;
    }
    Some(EdgeSet {
        kind: v["kind"].as_str().unwrap().into(),
        pitch: v.get("pitch").and_then(J::as_f64),
        overhang: v.get("overhang").and_then(J::as_f64),
    })
}
fn ej(e: &EdgeSet) -> J {
    let mut o = json!({ "kind": e.kind });
    if let Some(p) = e.pitch {
        o["pitch"] = json!(p);
    }
    if let Some(p) = e.overhang {
        o["overhang"] = json!(p);
    }
    o
}
fn rows(v: &J) -> Vec<(String, EdgeSet)> {
    v.as_array().unwrap().iter().map(|r| (r[0].as_str().unwrap().to_string(), es(&r[1]).unwrap())).collect()
}

#[test]
fn entries_keeps_and_clips() {
    let d = load("roof_edges_oracle.json");
    for e in d["entries"].as_array().unwrap() {
        let patch = &e["patch"];
        let undef = |k: &str| e["has"].as_array().unwrap().iter().any(|x| x == k);
        let nan = |k: &str| e["nan"].as_array().unwrap().iter().any(|x| x == k);
        // a patch key set to undefined / NaN replaces the stored number by "no number"
        let num =
            |k: &str| -> Option<Option<f64>> { if undef(k) || nan(k) { Some(None) } else { patch.get(k).and_then(J::as_f64).map(Some) } };
        let cur = es(&e["cur"]);
        let got = edge_entry(
            cur.as_ref(),
            e["kind"].as_str().unwrap(),
            patch.get("kind").and_then(J::as_str),
            num("pitch"),
            num("overhang"),
            f(&e["roofPitch"]),
        );
        close(&got.map_or(J::Null, |g| ej(&g)), &e["out"], &e.to_string());
    }
    for k in d["keeps"].as_array().unwrap() {
        let got = keep_overhangs(rows(&k["next"]), &rows(&k["prev"]));
        let got: Vec<J> = got.iter().map(|(a, b)| json!([a, ej(b)])).collect();
        close(&json!(got), &k["out"], &k.to_string());
    }
    for c in d["clips"].as_array().unwrap() {
        let poly: Vec<[f64; 2]> = c["poly"].as_array().unwrap().iter().map(|p| [f(&p[0]), f(&p[1])]).collect();
        let got = clip_band_local(&poly, c["axis"].as_u64().unwrap() as usize, f(&c["lo"]), f(&c["hi"]));
        close(&json!(got), &c["out"], &c.to_string());
    }
}
