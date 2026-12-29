//! rail-types.js 0.17 (draw/rail_types.rs) against the JavaScript: cleanSpec, railingTypeFromItem / railingTypeItem, typedRailingParts and planSymbol
//! (pure, as a list of calls), and typedRailingItems / styleTyped / ensureRailingType / readRailingTypes as scenarios that run their steps in ONE change
//! on a copy of the `open` base model and compare what every step returned or threw and every line that changed. Expected values come from the
//! JavaScript, in data/rail_types_oracle.json:
//!   node tests/rail_types_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::rail_types as rt;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, run_op};
use serde_json::{Value as J, json};

fn p3(v: &J) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn spec_j(s: &Option<rt::RailSpec>) -> J {
    s.as_ref().map_or(J::Null, rt::RailSpec::to_json)
}
fn parts_j(p: &rt::Parts) -> J {
    json!({
        "posts": p.posts.iter().map(|q| json!({ "p": q.p, "u": q.u, "size": q.size })).collect::<Vec<_>>(),
        // `top` is only on the top rail's bars
        "bars": p.bars.iter().map(|q| if q.top { json!({ "a": q.a, "b": q.b, "size": q.size, "round": q.round, "top": true, "mat": q.mat }) } else { json!({ "a": q.a, "b": q.b, "size": q.size, "round": q.round, "mat": q.mat }) }).collect::<Vec<_>>(),
        "balusters": p.balusters.iter().map(|q| json!({ "p": q.p, "size": q.size, "h": q.h, "u": q.u })).collect::<Vec<_>>(),
        "panels": p.panels.iter().map(|q| json!({ "a": q.a, "b": q.b, "z0": q.z0, "h": q.h, "thk": q.thk })).collect::<Vec<_>>(),
        "brackets": p.brackets.iter().map(|q| json!({ "p": q.p, "n": q.n, "reach": q.reach, "z": q.z })).collect::<Vec<_>>(),
        "length": p.length,
        "counts": { "posts": p.counts.posts, "balusters": p.counts.balusters, "panels": p.counts.panels, "panelArea": p.counts.panel_area, "infillRails": p.counts.infill_rails, "brackets": p.counts.brackets },
    })
}

#[test]
fn pure_railing_rules_match_the_javascript() {
    let d = load("rail_types_oracle.json");
    let mut n = 0;
    for (i, p) in d["pure"].as_array().unwrap().iter().enumerate() {
        let a = p["args"].as_array().unwrap();
        let got = match p["fn"].as_str().unwrap() {
            "cleanSpec" => spec_j(&rt::clean_spec(&a[0])),
            "railingTypeFromItem" => spec_j(&rt::railing_type_from_item(&a[0])),
            "railingTypeItem" => rt::railing_type_item(&a[0], Some(&a[1])).unwrap_or(J::Null),
            "typedRailingParts" => {
                let path: Vec<[f64; 3]> = a[0].as_array().unwrap().iter().map(p3).collect();
                parts_j(&rt::typed_railing_parts(&path, &rt::clean_spec(&a[1]).unwrap()))
            }
            "planSymbol" => {
                let path: Vec<[f64; 2]> = a[0].as_array().unwrap().iter().map(|q| [f(&q[0]), f(&q[1])]).collect();
                json!(rt::plan_symbol(&path, &rt::clean_spec(&a[1]).unwrap()))
            }
            o => panic!("unknown {o}"),
        };
        close(&got, &p["out"]["ok"], &format!("{}#{i}", p["fn"].as_str().unwrap()));
        n += 1;
    }
    assert!(n > 100);
}

fn step(w: &mut W<'_>, s: &J) -> Result<J, JsErr> {
    Ok(match s["fn"].as_str().unwrap_or("") {
        "ensure" => {
            let r = rt::ensure_railing_type(w, &s["spec"])?;
            json!({ "id": r.id, "guid": r.guid, "spec": r.spec.to_json() })
        }
        "read" => {
            J::Array(rt::read_railing_types(w)?.iter().map(|r| json!({ "id": r.id, "guid": r.guid, "spec": r.spec.to_json() })).collect())
        }
        "items" => {
            let spec = rt::clean_spec(&s["spec"]).unwrap();
            let path: Vec<[f64; 3]> = s["path"].as_array().unwrap().iter().map(p3).collect();
            let parts = rt::typed_railing_parts(&path, &spec);
            let prof = if s["railProfile"].as_bool() == Some(true) {
                Some(w.profile(&[[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]], None)?)
            } else {
                None
            };
            let items = rt::typed_railing_items(w, &parts, &spec, prof)?;
            if s["style"].as_bool() == Some(true) {
                rt::style_typed(w, &items, &spec)?;
            }
            J::Array(items.iter().map(|(id, m)| json!({ "id": id, "mat": m })).collect())
        }
        other => panic!("unknown step {other}"),
    })
}

#[test]
fn railing_parts_and_types_in_the_model_match_the_javascript() {
    let d = load("rail_types_oracle.json");
    let text = load("wall_write_bases_oracle.json")["info"]["open"]["text"].as_str().unwrap().to_string();
    for sc in d["scenarios"].as_array().unwrap() {
        let name = sc["name"].as_str().unwrap().to_string();
        let steps = sc["steps"].as_array().unwrap().clone();
        let want = sc["op"]["result"]["results"].clone();
        run_op(text.clone(), &sc["op"], move |w| {
            let mut results: Vec<J> = Vec::new();
            for s in &steps {
                results.push(match step(w, s) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({ "threw": e.0 }),
                });
            }
            for (i, r) in results.iter().enumerate() {
                close(r, &want[i], &format!("{name}: step {i} ({})", steps[i]["fn"]));
            }
            Ok(json!({ "results": results }))
        });
    }
}
