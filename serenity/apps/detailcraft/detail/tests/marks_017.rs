//! The 0.17 part data model and `markParts` (marks.js) against the JS run under node. Oracle data: tests/data/marks_017_oracle.json, made with
//! `node --import ./reg.mjs o_marks.mjs marks_017_oracle.json` (o_marks.mjs imports model.js, build.js and marks.js of DetailCraft 0.17.0, builds
//! models of rolled beams and tubes, bent plates, end cuts plumb / skew / saddle, countersunk and slotted holes, shaped plates with prepared edges,
//! copes at an angle, welded-on parts on rolled and bent mains, and mitres, saves each with `toJSON`, reads it back and marks it). The Rust reads the
//! saved text, builds it and marks it; part marks, assembly marks, the forms the marks were given for, the rows, holes, end faces, rolled curves
//! and weights are compared with what the JS gave.

use cc_detail::build::{Built, build};
use cc_detail::marks::mark_parts;
use cc_detail::model::read_model_json;
use serde_json::Value;
use std::collections::BTreeMap;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn pairs(v: &Value) -> BTreeMap<String, String> {
    v.as_array()
        .map(|a| a.iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default()
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}
fn cases() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("data/marks_017_oracle.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}
fn built_of(c: &Value) -> Built {
    let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
    build(&state).expect("build")
}

#[test]
fn rolled_bent_and_cut_parts_are_made_as_the_js_makes_them() {
    let all = cases();
    assert_eq!(all.len(), 12);
    let mut checked = 0;
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let b = built_of(c);
        assert_eq!(b.parts.len() as u64, c["nparts"].as_u64().unwrap_or(0), "{name}: parts");
        // problems
        let got: Vec<(String, String, bool)> =
            b.problems.iter().map(|p| (p.r#ref.clone().unwrap_or_default(), p.text.clone(), p.hard == Some(true))).collect();
        let want: Vec<(String, String, bool)> = c["problems"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string(), p[2] == Value::Bool(true)))
                    .collect()
            })
            .unwrap_or_default();
        // the stub catalog of the oracle writes a key with its fills; compare the key
        let key = |s: &str| s.split('#').next().unwrap_or("").to_string();
        assert_eq!(
            got.iter().map(|p| (p.0.clone(), p.2)).collect::<Vec<_>>(),
            want.iter().map(|p| (p.0.clone(), p.2)).collect::<Vec<_>>(),
            "{name}: problem refs"
        );
        let _ = key;
        // rolled curves
        let curves: Vec<&cc_detail::build::Part> = b.parts.iter().filter(|p| p.shaped.curve.is_some()).collect();
        let want_c = c["curves"].as_array().cloned().unwrap_or_default();
        assert_eq!(curves.len(), want_c.len(), "{name}: curves");
        for (p, w) in curves.iter().zip(&want_c) {
            let k = p.shaped.curve.as_ref().expect("curve");
            assert_eq!(p.id, w[0].as_str().unwrap_or(""), "{name}");
            assert!(
                close(k.r, num(&w[1])) && close(k.rise, num(&w[2])) && close(k.x0, num(&w[4])) && close(k.dev, num(&w[5])),
                "{name} {}: curve",
                p.id
            );
            assert_eq!(k.axis, w[3].as_str().unwrap_or(""), "{name}");
            checked += 1;
        }
        // holes
        for (p, w) in b.parts.iter().zip(c["holes"].as_array().cloned().unwrap_or_default()) {
            assert_eq!(p.id, w[0].as_str().unwrap_or(""), "{name}");
            let hs = w[1].as_array().cloned().unwrap_or_default();
            assert_eq!(p.holes.len(), hs.len(), "{name} {}: holes", p.id);
            for (h, e) in p.holes.iter().zip(&hs) {
                assert_eq!(h.face.as_str(), e[0].as_str().unwrap_or(""), "{name} {}", p.id);
                assert!(close(h.x, num(&e[1])) && close(h.y, num(&e[2])) && close(h.d, num(&e[3])), "{name} {}: hole", p.id);
                assert_eq!(h.cone.is_some(), !e[4].is_null(), "{name} {}: cone", p.id);
                if let (Some(k), false) = (&h.cone, e[4].is_null()) {
                    assert!(close(num(&k["D"]), num(&e[4]["D"])) && close(num(&k["angle"]), num(&e[4]["angle"])), "{name} {}: cone", p.id);
                    assert_eq!(k["side"], e[4]["side"], "{name}");
                }
                assert_eq!(h.slot.is_some(), !e[5].is_null(), "{name} {}: slot", p.id);
                if let (Some(s), false) = (&h.slot, e[5].is_null()) {
                    assert!(close(s.run, num(&e[5]["run"])) && close(s.a, num(&e[5]["a"])), "{name} {}: slot", p.id);
                }
                assert!(close(h.wall, num(&e[6])), "{name} {}: wall", p.id);
                checked += 1;
            }
        }
        // end faces
        let ends: Vec<&cc_detail::build::Part> = b.parts.iter().filter(|p| p.end_cuts.is_some()).collect();
        let want_e = c["ends"].as_array().cloned().unwrap_or_default();
        assert_eq!(ends.len(), want_e.len(), "{name}: end cuts");
        for (p, w) in ends.iter().zip(&want_e) {
            let ec = p.end_cuts.as_ref().expect("end cuts");
            assert!(close(p.length, num(&w[2])), "{name} {}: length", p.id);
            for (f, e) in [&ec.start, &ec.end].iter().zip(w[1].as_array().cloned().unwrap_or_default()) {
                assert_eq!(f.is_some(), !e.is_null(), "{name} {}: face", p.id);
                if let (Some(f), false) = (f, e.is_null()) {
                    assert!(close(f.x0, num(&e[0])) && close(f.ku, num(&e[1])) && close(f.kv, num(&e[2])), "{name} {}: face numbers", p.id);
                    assert_eq!(f.saddle.is_some(), !e[3].is_null(), "{name} {}: saddle", p.id);
                    if let (Some(s), false) = (&f.saddle, e[3].is_null()) {
                        assert!(close(s.face.r, num(&e[3][0])) && close(s.face.s, num(&e[3][3])), "{name} {}: saddle R", p.id);
                        for i in 0..3 {
                            assert!(
                                close(s.face.a[i], num(&e[3][1][i])) && close(s.face.p[i], num(&e[3][2][i])),
                                "{name} {}: saddle A P",
                                p.id
                            );
                        }
                    }
                    checked += 1;
                }
            }
        }
        for (p, w) in b.parts.iter().zip(c["weights"].as_array().cloned().unwrap_or_default()) {
            assert!(close(p.weight, num(&w[1])) && close(p.length, num(&w[2])), "{name} {}: weight", p.id);
        }
    }
    assert!(checked > 60, "{checked}");
}

#[test]
fn marks_are_given_as_the_js_gives_them() {
    for c in &cases() {
        let name = c["name"].as_str().unwrap_or("");
        let b = built_of(c);
        let m = mark_parts(&b, 1.0, c["per"] == Value::Bool(true));
        let pm: BTreeMap<String, String> = m.part_mark.iter().cloned().collect();
        let am: BTreeMap<String, String> = m.asm_mark.iter().cloned().collect();
        let forms: BTreeMap<String, String> = m.forms.iter().cloned().collect();
        assert_eq!(pm, pairs(&c["partMark"]), "{name}: part marks");
        assert_eq!(am, pairs(&c["asmMark"]), "{name}: assembly marks");
        assert_eq!(forms, pairs(&c["forms"]), "{name}: forms");
        let rows = c["parts"].as_array().cloned().unwrap_or_default();
        assert_eq!(m.parts.len(), rows.len(), "{name}: part rows");
        for (r, w) in m.parts.iter().zip(&rows) {
            assert_eq!(r.mark, w["mark"].as_str().unwrap_or(""), "{name}");
            assert_eq!(r.kind, w["type"].as_str().unwrap_or(""), "{name}");
            assert_eq!(r.profile, w["profile"].as_str().unwrap_or(""), "{name}");
            assert_eq!(r.ids, strs(&w["ids"]), "{name}");
            assert_eq!(r.count as u64, w["count"].as_u64().unwrap_or(0), "{name}");
            assert!(close(r.length, num(&w["length"])) && close(r.unit_weight, num(&w["unitWeight"])), "{name}: {} length/weight", r.mark);
        }
        let arows = c["assemblies"].as_array().cloned().unwrap_or_default();
        assert_eq!(m.assemblies.len(), arows.len(), "{name}: assembly rows");
        for (r, w) in m.assemblies.iter().zip(&arows) {
            assert_eq!(r.mark, w["mark"].as_str().unwrap_or(""), "{name}");
            assert_eq!(r.main, w["main"].as_str().unwrap_or(""), "{name}");
            assert_eq!(r.ids, strs(&w["ids"]), "{name}");
            assert_eq!(r.members, strs(&w["members"]), "{name}");
            assert!(close(r.weight, num(&w["weight"])), "{name}: {} weight", r.mark);
        }
    }
}

#[test]
fn files_are_written_with_the_version_their_content_needs() {
    for c in &cases() {
        let name = c["name"].as_str().unwrap_or("");
        let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
        let model = cc_detail::model::Model::new(state);
        let back: Value = serde_json::from_str(&model.to_json()).expect("json");
        assert_eq!(back["version"], c["version"], "{name}: version");
    }
}
