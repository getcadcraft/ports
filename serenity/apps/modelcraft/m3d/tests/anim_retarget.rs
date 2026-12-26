//! JS-oracle tests for `cc_m3d::anim_retarget` (anim/retarget.js: `boneKey`, `matchBones`, `rigsInAction`, `trackMap`,
//! `qm`, `qc`) and `cc_m3d::anim_graph` (anim/graph.js: `toPx`, `fromPx`, `trackOf`). Expected values are the Node
//! output of the 0.16.0 JavaScript (`data/anim_retarget_oracle.json`; `node o_ret.mjs`, where `retarget.mjs` and
//! `graph.mjs` are the two modules with their imports made absolute and an `export` line added for their unexported
//! helpers; no other change).

use cc_m3d::anim_graph::*;
use cc_m3d::anim_retarget::*;
use cc_m3d::anim_rig::{Bone, Rig};
use serde_json::Value;

const ORACLE: &str = include_str!("data/anim_retarget_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn rig(names: &[&str]) -> Rig {
    Rig {
        id: "r".into(),
        name: "r".into(),
        def: "d".into(),
        mode: "lbs".into(),
        bones: names
            .iter()
            .enumerate()
            .map(|(i, n)| Bone {
                id: format!("b{i}"),
                name: (*n).into(),
                parent: String::new(),
                head: [0.0; 3],
                tail: [0.0, 0.0, 1.0],
                roll: 0.0,
                deform: true,
            })
            .collect(),
    }
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

#[test]
fn bone_keys() {
    let o = oracle();
    for e in o["keys"].as_array().unwrap() {
        let name = e[0].as_str().unwrap();
        let (k, s) = bone_key(name);
        assert_eq!(k, e[1]["key"].as_str().unwrap(), "key of {name:?}");
        assert_eq!(s, e[1]["side"].as_str().unwrap(), "side of {name:?}");
    }
}

#[test]
fn matching() {
    let o = oracle();
    for e in o["match"].as_array().unwrap() {
        let s: Vec<String> = strs(&e["s"]);
        let d: Vec<String> = strs(&e["d"]);
        let sr: Vec<&str> = s.iter().map(|x| x.as_str()).collect();
        let dr: Vec<&str> = d.iter().map(|x| x.as_str()).collect();
        let m = match_bones(Some(&rig(&sr)), Some(&rig(&dr)));
        let w = &e["r"];
        let pairs: Vec<(String, String)> =
            w["pairs"].as_array().unwrap().iter().map(|p| (p["src"].as_str().unwrap().into(), p["dst"].as_str().unwrap().into())).collect();
        assert_eq!(m.pairs, pairs);
        assert_eq!(m.unmatched_src, strs(&w["unmatchedSrc"]));
        assert_eq!(m.unmatched_dst, strs(&w["unmatchedDst"]));
    }
    let m = match_bones(None, Some(&rig(&["x"])));
    assert!(m.pairs.is_empty() && m.unmatched_src.is_empty());
    assert_eq!(m.unmatched_dst, strs(&o["matchNull"][0]["unmatchedDst"]));
    let m = match_bones(None, None);
    assert!(m.pairs.is_empty() && m.unmatched_dst.is_empty());
    // bones with only an id (the name falls back to it)
    let mk = |ids: &[&str]| Rig {
        bones: ids
            .iter()
            .map(|i| Bone {
                id: (*i).into(),
                name: String::new(),
                parent: String::new(),
                head: [0.0; 3],
                tail: [0.0; 3],
                roll: 0.0,
                deform: true,
            })
            .collect(),
        ..rig(&[])
    };
    let m = match_bones(Some(&mk(&["Spine1", "l_hand"])), Some(&mk(&["chest", "LeftHand"])));
    let w = &o["matchIdOnly"];
    let pairs: Vec<(String, String)> =
        w["pairs"].as_array().unwrap().iter().map(|p| (p["src"].as_str().unwrap().into(), p["dst"].as_str().unwrap().into())).collect();
    assert_eq!(m.pairs, pairs);
}

#[test]
fn actions_and_tracks() {
    let o = oracle();
    let anim = &o["anim"];
    for (i, id) in ["a1", "a2", "a3", "missing"].iter().enumerate() {
        assert_eq!(rigs_in_action(anim, &Value::String((*id).into())), strs(&o["rigsIn"][i]), "{id}");
    }
    assert!(rigs_in_action(&serde_json::json!({}), &Value::String("a1".into())).is_empty());
    let props: Vec<Value> = anim["actions"][0]["props"].as_array().unwrap().iter().filter(|p| p["target"].is_string()).cloned().collect();
    for (i, id) in ["r1", "r-2", "q"].iter().enumerate() {
        let got = track_map(&props, id);
        let want = o["trackMap"][i].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{id}");
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.0, w[0].as_str().unwrap());
            assert_eq!(&Value::Object(g.1.clone()), &w[1], "{id} {}", g.0);
        }
    }
    assert!(track_map(&[], "r1").is_empty());
    let q = qm([0.1, 0.2, 0.3, 0.9], [0.5, -0.5, 0.5, 0.5]);
    for (a, b) in q.iter().zip(o["q"][0].as_array().unwrap()) {
        assert!((a - b.as_f64().unwrap()).abs() < 1e-12);
    }
    assert_eq!(qc([1.0, 2.0, 3.0, 4.0]).to_vec(), vec![-1.0, -2.0, -3.0, 4.0]);
}

#[test]
fn graph_view() {
    let o = oracle();
    let base = View { t0: 0.0, t1: 10.0, v0: -5.0, v1: 5.0, w: 412.0, h: 224.0, pad: None };
    let views = [base, View { pad: Some(0.0), ..base }, View { pad: Some(30.0), t0: 2.0, t1: 2.0, ..base }];
    for (v, e) in views.iter().zip(o["px"].as_array().unwrap()) {
        let to = [[0.0, 0.0], [10.0, 5.0], [3.3, -1.2], [-1.0, 9.0]];
        for (p, w) in to.iter().zip(e["to"].as_array().unwrap()) {
            let g = to_px(v, p[0], p[1]);
            for k in 0..2 {
                // an undefined view (t0 = t1) gives ±Infinity / NaN, which JSON writes as null
                match w[k].as_f64() {
                    Some(x) => assert!((g[k] - x).abs() < 1e-9, "{g:?} vs {w}"),
                    None => assert!(!g[k].is_finite()),
                }
            }
        }
        let from = [[12.0, 12.0], [400.0, 212.0], [100.0, 100.0], [-5.0, 500.0]];
        for (p, w) in from.iter().zip(e["from"].as_array().unwrap()) {
            let g = from_px(v, p[0], p[1]);
            for k in 0..2 {
                match w[k].as_f64() {
                    Some(x) => assert!((g[k] - x).abs() < 1e-9, "{g:?} vs {w}"),
                    None => assert!(!g[k].is_finite()),
                }
            }
        }
    }
    let ga = serde_json::json!({"props": [{"target": "camera"}, {"target": "render"}]});
    for e in o["trackOf"].as_array().unwrap().iter().take(11) {
        let t = e[0].as_str().unwrap();
        let got = track_of(&ga, t).map(|x| x["target"].as_str().unwrap().to_string());
        assert_eq!(got.as_deref(), e[1].as_str(), "trackOf {t:?}");
    }
    assert!(track_of(&serde_json::json!({}), "p0").is_none());
    assert!(track_of(&serde_json::json!({"props": null}), "p0").is_none());
}
