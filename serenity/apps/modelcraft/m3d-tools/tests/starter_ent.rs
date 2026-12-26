//! JS-oracle tests for the entourage half of `cc_m3d_tools::starter` (starter.js at modelcraft-v0.16.0, Node, on real
//! `Model`s): `buildStarter('ent-<slug>')` for nine items and a bogus one, `buildEntourage` with recolour, omit and key
//! (an empty colour, a part that does not exist, an unknown slug), `buildUmbrella` for three colours, and the starter
//! list. Part names are catalog text (Node has no catalog), so each definition is compared by kind, starter, counts,
//! face colours, softened edges and coordinate sums, and each placement by its matrix.
//! Oracle: `node starter.mjs > data/starter_ent_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d_tools::starter::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/starter_ent_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn dstate(d: &cc_m3d::Def) -> Value {
    let (mut s, mut w, mut k) = ([0.0f64; 3], 0.0f64, 0.0f64);
    for p in d.verts.values() {
        for i in 0..3 {
            s[i] += p[i];
        }
        k += 1.0;
        w += k * (p[0] + 2.0 * p[1] + 3.0 * p[2]);
    }
    let mut cols = serde_json::Map::new();
    for f in d.faces.values() {
        let c = f.color.clone().unwrap_or_else(|| "none".into());
        let n = cols.get(&c).and_then(Value::as_f64).unwrap_or(0.0);
        cols.insert(c, json!(n + 1.0));
    }
    json!({"kind": d.kind, "starter": d.starter, "nv": d.verts.len(), "nf": d.faces.len(), "ne": d.edges.len(),
        "soft": d.edges.values().filter(|e| e.soft).count(), "s": s.to_vec(), "w": w, "cols": cols})
}
fn comp(m: &Model, id: &Option<String>) -> Value {
    let Some(c) = id.as_ref().and_then(|i| m.def(i)) else { return Value::Null };
    json!({"comp": dstate(c), "insts": c.insts.values().map(|i| json!({"m": i.m.to_vec(), "def": m.def(&i.def).map_or(Value::Null, dstate)})).collect::<Vec<_>>()})
}
fn run(f: impl FnOnce(&mut Model) -> cc_m3d::Res<Option<String>>) -> Value {
    let mut m = Model::new();
    let mut id = None;
    if let Err(e) = m.change("x", |m| {
        id = f(m)?;
        Ok(())
    }) {
        return json!({"error": format!("{e:?}")});
    }
    json!({"comp": comp(&m, &id), "ndefs": m.defs.len()})
}

#[test]
fn entourage_starters() {
    let o = oracle(ORACLE);
    let ids: Vec<String> = starter_list().iter().map(|x| x.0.clone()).collect();
    let want: Vec<String> = list(&o["list"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
    assert_eq!(ids, want);
    for r in list(&o["build"]) {
        let slug = r[0].as_str().unwrap_or("");
        let name = if slug == "plain-name" { None } else { Some("N") };
        let id = if slug == "plain-name" { "ent-tree-columnar-7m".to_string() } else { format!("ent-{slug}") };
        same(&run(|m| build_starter(m, &id, name)), &r[1], &format!("buildStarter {id}"));
    }
}

#[test]
fn entourage_scenes_and_umbrellas() {
    let o = oracle(ORACLE);
    for r in list(&o["ent"]) {
        let slug = r[0].as_str().unwrap_or("");
        let name = r[1].as_str();
        let (mut rc, mut om): (Vec<(&str, &str)>, Vec<&str>) = (vec![], vec![]);
        if let Some(m) = r[2]["recolor"].as_object() {
            rc = m.iter().map(|(k, v)| (k.as_str(), v.as_str().unwrap_or(""))).collect();
        }
        if let Some(a) = r[2]["omit"].as_array() {
            om = a.iter().filter_map(Value::as_str).collect();
        }
        let key = r[2]["key"].as_str().unwrap_or("");
        same(&run(|m| build_entourage(m, slug, name, &rc, &om, key)), &r[3], &format!("buildEntourage {slug} {}", r[2]));
    }
    for r in list(&o["umb"]) {
        same(&run(|m| build_umbrella(m, r[0].as_str().unwrap_or(""), r[1].as_str()).map(Some)), &r[2], &format!("buildUmbrella {}", r[0]));
    }
}
