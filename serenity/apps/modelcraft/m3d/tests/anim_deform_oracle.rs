//! `cc_m3d::anim_model::deform_plan` (what anim/deform.js `animateDeformer` hands the deformer, 0.17.0) against the JS under
//! Node: `node dp.mjs` runs `animateDeformer` on a recording deformer and writes `data/anim_deform_oracle.json`.
//! Numbers compare to 1e-9 (relative).

use cc_m3d::anim_doc::OMap;
use cc_m3d::anim_model::deform_plan;
use serde_json::Value;

const ORACLE: &str = include_str!("data/anim_deform_oracle.json");

fn near(a: f64, b: f64, at: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{at}: {a} vs {b}");
}

#[test]
fn the_deformer_is_given_what_the_javascript_gives_it() {
    let o: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let mut vals: OMap<Vec<f64>> = OMap::new();
    for e in o["vals"].as_array().cloned().unwrap_or_default() {
        let v: Vec<f64> = e[1].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
        vals.set(e[0].as_str().unwrap_or(""), v);
    }
    let plan = deform_plan(&o["anim"], &vals, None);
    let want = &o["plan"];
    let ws = want["shaped"].as_array().cloned().unwrap_or_default();
    assert_eq!(plan.shaped.len(), ws.len());
    assert!(!ws.is_empty());
    for (g, w) in plan.shaped.iter().zip(&ws) {
        assert_eq!(Some(g.0.as_str()), w[0].as_str());
        let wk = w[1].as_array().cloned().unwrap_or_default();
        assert_eq!(g.1.len(), wk.len());
        for (a, b) in g.1.iter().zip(&wk) {
            assert_eq!(Some(a.0.as_str()), b[0].as_str());
            near(a.1, b[1].as_f64().unwrap_or(f64::NAN), "weight");
        }
    }
    let wk = want["skinned"].as_array().cloned().unwrap_or_default();
    assert_eq!(plan.skinned.len(), wk.len());
    for (g, w) in plan.skinned.iter().zip(&wk) {
        assert_eq!((Some(g.0.as_str()), Some(g.1.as_str())), (w[0].as_str(), w[1].as_str()));
        let m = w[2].as_array().cloned().unwrap_or_default();
        assert_eq!(g.2.len(), m.len());
        for (i, (a, b)) in g.2.iter().zip(&m).enumerate() {
            near(*a, b.as_f64().unwrap_or(f64::NAN), &format!("skin[{i}]"));
        }
    }
}
