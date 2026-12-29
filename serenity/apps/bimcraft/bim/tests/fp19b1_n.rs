//! Writing footings, strip footings and piles (model-footings.js; draw/model_footings.rs, draw/struct_types.rs): placed, changed and removed
//! step by step on data/fp19f4_ops_base.ifc, the footings, piles, types, materials, sets and quantities read back after every step.
//! Expected values come from the JavaScript (BimCraft 0.17.0), run through the real `op`, recorded in data/fp19b1_n_oracle.json by:
//!   node tests/fp19b1_n_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use std::sync::Arc;

use cc_bim::draw::joins_read::material_key;
use cc_bim::draw::levels::read_levels;
use cc_bim::draw::model_footings as mf;
use cc_bim::draw::writer::W;
use cc_bim::wapi::{Api, P};
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp19b1_n_oracle.json");
const BASE: &str = include_str!("data/fp19f4_ops_base.ifc");

fn pj(p: &P) -> J {
    match p {
        P::Num(n) => json!(n),
        P::Bool(b) => json!(b),
        o => json!(o.string()),
    }
}
fn strip(v: J) -> J {
    match v {
        // ids, GlobalIds and the cap a pile names (a GlobalId) are the writers' own; whether a pile has a cap is kept
        J::Object(m) => J::Object(
            m.into_iter()
                .filter(|(k, _)| !matches!(k.as_str(), "id" | "ids" | "guid" | "storey" | "made"))
                .map(|(k, x)| if k == "cap" { (k, json!(x.as_str().is_some_and(|c| !c.is_empty()))) } else { (k, strip(x)) })
                .collect(),
        ),
        J::Array(a) => J::Array(a.into_iter().map(strip).collect()),
        o => o,
    }
}
fn lines(w: &mut W<'_>, cls: &str) -> J {
    let mut out = Vec::new();
    for id in w.ids(cls) {
        let l = w.must(id).expect("line");
        let mut q = Vec::new();
        for set in ["Qto_FootingBaseQuantities", "Qto_PileBaseQuantities"] {
            if let Some((_, _, d)) = w.def_named(id, set).expect("def") {
                for h in d.a("Quantities").hrefs() {
                    let x = w.must(h).expect("q");
                    let v = ["VolumeValue", "AreaValue", "LengthValue"]
                        .iter()
                        .map(|k| x.a(k).val())
                        .find(|v| !matches!(v, P::Null | P::Undef))
                        .map_or(f64::NAN, |v| v.number());
                    q.push(json!([x.a("Name").val_str().unwrap_or_default(), v]));
                }
            }
        }
        let mut sets = Map::new();
        for n in ["Pset_FootingCommon", "Pset_PileCommon"] {
            if let Some(p) = w.read_pset(id, n).expect("pset") {
                sets.insert(n.to_string(), J::Object(p.iter().map(|(k, v)| (k.clone(), pj(v))).collect()));
            }
        }
        let cons = if l.get("ConstructionType").is_some() { l.a("ConstructionType").val_str().map_or(J::Null, J::String) } else { J::Null };
        out.push(json!({ "name": l.a("Name").val_str(), "predefined": l.a("PredefinedType").val_str(), "cons": cons, "material": material_key(w, id).expect("material"),
            "q": q, "sets": sets, "placed": l.a("ObjectPlacement").href().is_some() }));
    }
    J::Array(out)
}
fn state(w: &mut W<'_>) -> J {
    let footings: Vec<J> = mf::read_footings(w, None).expect("footings").iter().map(mf::FootingRec::to_json).collect();
    let piles: Vec<J> = mf::read_piles(w, None).expect("piles").iter().map(mf::PileRec::to_json).collect();
    let mut types = Vec::new();
    for cls in ["IFCFOOTINGTYPE", "IFCPILETYPE"] {
        for id in w.ids(cls) {
            types.push(json!(w.must(id).expect("type").a("Name").val_str()));
        }
    }
    let mut typed: Map<String, J> = Map::new();
    for rid in w.ids("IFCRELDEFINESBYTYPE") {
        let r = w.must(rid).expect("rel");
        let t = w.must(r.a("RelatingType").href().expect("type")).expect("type").a("Name").val_str().unwrap_or_default();
        let n = r.a("RelatedObjects").hrefs().len() as i64;
        let cur = typed.get(&t).and_then(J::as_i64).unwrap_or(0);
        typed.insert(t, json!(cur + n));
    }
    let mut mats = Vec::new();
    for id in w.ids("IFCMATERIAL") {
        mats.push(json!(w.must(id).expect("mat").a("Name").val_str()));
    }
    let mut solids = Vec::new();
    for id in w.ids("IFCEXTRUDEDAREASOLID") {
        solids.push(json!(w.must(id).expect("solid").a("Depth").val().number()));
    }
    json!({ "footings": footings, "piles": piles, "footingLines": lines(w, "IFCFOOTING"), "pileLines": lines(w, "IFCPILE"), "types": types, "typed": typed, "materials": mats, "solids": solids })
}

#[test]
fn fp19b1_footings_and_piles_are_written_as_the_javascript_writes_them() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let mut api = Api::open(Arc::from(BASE.as_bytes().to_vec().into_boxed_slice()), 1).expect("the model opens");
    let mut w = W::new(&mut api).expect("writer");
    let lv = read_levels(&mut w).expect("levels")[0].clone();
    let mut bad: Vec<String> = Vec::new();
    for (i, s) in doc["steps"].as_array().expect("steps").iter().enumerate() {
        let (f, a) = (s["fn"].as_str().unwrap_or(""), &s["args"]);
        let mut spec = a[0].clone();
        if spec.get("storey").and_then(J::as_str) == Some(&lv_guid_placeholder()) {
            spec["storey"] = json!(lv.guid);
        }
        let footing_guid = |w: &mut W<'_>, ix: usize| {
            mf::read_footings(w, None).expect("footings").get(ix).map(|x| x.guid.clone()).unwrap_or_else(|| "nothere".into())
        };
        let pile_guid = |w: &mut W<'_>, ix: usize| {
            mf::read_piles(w, None).expect("piles").get(ix).map(|x| x.guid.clone()).unwrap_or_else(|| "nothere".into())
        };
        let got = w
            .run(|w| match f {
                "placeFootings" => mf::place_footings(w, &spec, None).map(|o| o.to_json()),
                "placeStrips" => mf::place_strips(w, &spec, None).map(|o| o.to_json()),
                "placePiles" => mf::place_piles(w, &spec).map(|o| o.to_json()),
                "changeFooting" => {
                    let g = match a[0].as_u64() {
                        Some(ix) => footing_guid(w, ix as usize),
                        None => "nothere".into(),
                    };
                    mf::change_footing(w, &g, &a[1], None).map(|o| o.to_json())
                }
                "changePile" => {
                    let g = match a[0].as_u64() {
                        Some(ix) => pile_guid(w, ix as usize),
                        None => "nothere".into(),
                    };
                    mf::change_pile(w, &g, &a[1]).map(|o| o.to_json())
                }
                "removeFootings" => {
                    let gs: Vec<String> = a[0]
                        .as_array()
                        .map(|l| l.iter().map(|x| footing_guid(w, x.as_u64().unwrap_or(0) as usize)).collect())
                        .unwrap_or_default();
                    mf::remove_footings(w, &gs, None).map(|o| o.to_json())
                }
                "removePiles" => {
                    let gs: Vec<String> = a[0]
                        .as_array()
                        .map(|l| l.iter().map(|x| pile_guid(w, x.as_u64().unwrap_or(0) as usize)).collect())
                        .unwrap_or_default();
                    mf::remove_piles(w, &gs).map(|o| o.to_json())
                }
                other => panic!("unknown step {other}"),
            })
            .map(|(v, _)| v)
            .map_err(|e| e.0);
        match (&got, s.get("throws").and_then(J::as_str)) {
            (Err(k), Some(want)) => {
                if k != want {
                    bad.push(format!("step#{i} {f}: refused with {k}, JS {want}"));
                }
            }
            (Ok(_), None) => {}
            (g, t) => bad.push(format!("step#{i} {f}: Rust {:?}, JS throws {t:?}", g.as_ref().map(|_| "ok"))),
        }
        let st = state(&mut w);
        if let Err(e) = fp19f_common::same(&strip(st), &strip(s["state"].clone()), &format!("step#{i} {f}")) {
            bad.push(e);
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(8).collect::<Vec<_>>());
}
fn lv_guid_placeholder() -> String {
    "2BZcAxAFjFDvARdcNdGZPs".to_string()
}
