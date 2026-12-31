//! `paintPreviewPlan` of paint-preview-plan.js (0.17.0) against the JS run under Node on a real `Model` of boxes (a group of coloured faces with a group in it placed twice,
//! one hidden, a component placed twice): faces, placements, mixed, inside the groups, nothing to paint, paths that are not there, the size limit.
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_paint_preview.mjs tests/data/paint_preview_017_oracle.json`.

mod m4common;
use cc_m3d::Model;
use cc_m3d::ops::Sel;
use cc_m3d::paint_preview_plan::{PREVIEW_MAX_FACES, Preview, paint_preview_plan};
use m4common::same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn nums(v: &Value) -> Vec<f64> {
    list(v).iter().filter_map(Value::as_f64).collect()
}

#[test]
fn plans_as_the_js_makes_them() {
    let o: Value = serde_json::from_str(include_str!("data/paint_preview_017_oracle.json")).expect("oracle");
    let mut m = Model::new();
    m.load(&serde_json::from_str::<Value>(o["text"].as_str().unwrap_or("")).expect("text"), false).expect("load");
    let (mut plans, mut overs, mut nones) = (0, 0, 0);
    for c in list(&o["cases"]) {
        let name = c["name"].as_str().unwrap_or("");
        let sel: Vec<Sel> =
            list(&c["sel"]).iter().map(|s| Sel::new(s["t"].as_str().unwrap_or(""), s["id"].as_f64().unwrap_or(f64::NAN))).collect();
        let max = c["max"].as_f64().unwrap_or(PREVIEW_MAX_FACES);
        let got = paint_preview_plan(&m, &nums(&c["path"]), &sel, c["c"].as_str(), max);
        let want = &c["r"];
        match got {
            None => {
                assert!(want.is_null(), "{name}: JS made a plan");
                nones += 1;
            }
            Some(Preview::Over(n)) => {
                same(&json!(n), &want["over"], name);
                overs += 1;
            }
            Some(Preview::Plan(p)) => {
                let chain: Vec<Value> = p.chain.iter().map(|l| json!([l.def, l.color])).collect();
                let got = json!({"c": p.c, "def": p.def, "chain": chain, "dflt": p.dflt, "faces": p.faces, "insts": p.insts, "own": p.own, "n": p.n});
                same(&got, want, name);
                plans += 1;
            }
        }
    }
    assert_eq!((plans, overs, nones), (12, 4, 6));
}
