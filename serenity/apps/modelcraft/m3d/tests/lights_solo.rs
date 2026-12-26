//! JS-oracle tests for `cc_m3d::lights_solo` (lights-solo-mc.js at modelcraft-v0.16.0, Node): isSolo, soloPlan with
//! and without a record, duplicateLight.
//! Oracle: `node solo.mjs > data/lights_solo_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::lights_solo::*;
use cc_m3d::model::Light;
use cc_m3d::omap::IdMap;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/lights_solo_oracle.json");

fn light(on: bool, name: &str) -> Light {
    Light {
        kind: "point".into(),
        p: [1.0, 2.0, 3.0],
        dir: [0.0, 0.0, -1.0],
        color: "#fff".into(),
        lumens: 800.0,
        angle: 45.0,
        size: [1.0, 2.0],
        on,
        name: name.into(),
    }
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[test]
fn solo() {
    let o = oracle(ORACLE);
    for r in list(&o["out"]) {
        let mut lights: IdMap<Light> = IdMap::new();
        for (i, on) in list(&r["on"]).iter().enumerate() {
            lights.set(i as f64 + 1.0, light(on.as_bool().unwrap_or(false), &format!("L{i}")));
        }
        let id = r["id"].as_f64().unwrap_or(0.0);
        let was: Option<Was> = r["was"]
            .as_array()
            .map(|a| a.iter().map(|p| (p[0].as_f64().unwrap_or(0.0).to_bits(), p[1].as_bool().unwrap_or(false))).collect());
        assert_eq!(json!(is_solo(&lights, id)), r["solo"], "isSolo {r}");
        let p = solo_plan(&lights, id, was.as_ref());
        same(&json!(p.patches.iter().map(|(k, on)| json!([k, on])).collect::<Vec<_>>()), &r["patches"], "patches");
        let prev = p.was.map(|w| {
            let mut v: Vec<_> = w.into_iter().map(|(k, on)| (f64::from_bits(k), on)).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            json!(v.iter().map(|(k, on)| json!([k, on])).collect::<Vec<_>>())
        });
        same(&prev.unwrap_or(Value::Null), &r["prev"], "prev");
    }
    for r in list(&o["dup"]) {
        let src = light(r[0]["on"].as_bool().unwrap_or(false), r[0]["name"].as_str().unwrap_or(""));
        let d = duplicate_light(&src, r[1].as_f64().unwrap_or(0.0));
        same(&json!(d.p.to_vec()), &r[2]["p"], "p");
        assert_eq!(json!(d.name), r[2]["name"]);
        assert_eq!(json!(d.on), r[2]["on"]);
    }
}
