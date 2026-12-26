//! JS-oracle tests for `cc_m3d::solid_tris` (solids.js at modelcraft-v0.16.0, Node): shells, insideBody, outerBodies,
//! volume6, smoothIds, nothing (private ones loaded by copying the module with its names exported) and softenSmooth
//! on hand-built mesh definitions.
//! Oracle: `node solidtris.mjs > data/solid_tris_oracle.json`, `node soften.mjs > data/soften_smooth_oracle.json`.

mod m4common;
use cc_m3d::def::{Def, Edge, Face};
use cc_m3d::solid_tris::*;
use m4common::{oracle, same};
use serde_json::{Value, json};
use std::collections::HashMap;

const A: &str = include_str!("data/solid_tris_oracle.json");
const B: &str = include_str!("data/soften_smooth_oracle.json");

fn tris_of(v: &Value) -> Vec<Tri> {
    let p = |q: &Value| [q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0), q[2].as_f64().unwrap_or(0.0)];
    v.as_array().map(|a| a.iter().map(|t| [p(&t[0]), p(&t[1]), p(&t[2])]).collect()).unwrap_or_default()
}

#[test]
fn bodies_and_volumes() {
    let o = oracle(A);
    let cases = o["cases"].as_object().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 8);
    for (name, c) in cases {
        let tris = tris_of(&c["tris"]);
        let sh = shells(&tris);
        same(&json!(sh.iter().map(Vec::len).collect::<Vec<_>>()), &c["shells"], &format!("{name} shells"));
        same(&json!(volume6(&tris)), &c["volume6"], &format!("{name} volume6"));
        same(&json!(outer_bodies(&sh).iter().map(Vec::len).collect::<Vec<_>>()), &c["outer"], &format!("{name} outer"));
        let (ids, next) = smooth_ids(&tris, 7.0);
        same(&json!({"ids": ids, "next": next}), &c["smooth"], &format!("{name} smooth"));
        assert_eq!(json!(nothing(&tris)), c["nothing"], "{name} nothing");
        let ins: Vec<Value> =
            [[0.5, 0.5, 0.5], [3.0, 3.0, 3.0], [0.0, 0.0, 0.0], [0.5, 0.5, 1.0]].iter().map(|p| json!(inside_body(*p, &tris))).collect();
        assert_eq!(Value::Array(ins), c["inside"], "{name} inside");
    }
}

#[test]
fn soften() {
    let o = oracle(B);
    for c in o.as_array().cloned().unwrap_or_default() {
        let tris = tris_of(&c["tris"]);
        let soft_of: Vec<bool> = c["pat"].as_array().map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_default();
        let mut nd = Def::new("d", "group", "d");
        let (mut vid, mut nv, mut nf, mut ne): (HashMap<String, f64>, f64, f64, f64) = (HashMap::new(), 1.0, 1.0, 1.0);
        let mut eid: HashMap<(u64, u64), f64> = HashMap::new();
        for t in &tris {
            let mut l = Vec::new();
            for p in t {
                let k = format!("{p:?}");
                let id = *vid.entry(k).or_insert_with(|| {
                    nd.verts.set(nv, *p);
                    nv += 1.0;
                    nv - 1.0
                });
                l.push(id);
            }
            nd.faces.set(nf, Face { loops: vec![l.clone()], color: None, hidden: false });
            nf += 1.0;
            for i in 0..3 {
                let (a, b) = (l[i], l[(i + 1) % 3]);
                let k = if a < b { (a.to_bits(), b.to_bits()) } else { (b.to_bits(), a.to_bits()) };
                if let std::collections::hash_map::Entry::Vacant(e) = eid.entry(k) {
                    e.insert(ne);
                    nd.edges.set(ne, Edge { a, b, soft: soft_of[ne as usize], curve: None, hidden: false });
                    ne += 1.0;
                }
            }
        }
        let ids: Option<Vec<f64>> = c["ids"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect());
        let merge = soften_smooth(&mut nd, &tris, ids.as_deref());
        let soft: Vec<Value> = nd.edges.iter().map(|(id, e)| json!([id, e.soft])).collect();
        same(&json!({"merge": merge, "soft": soft}), &json!({"merge": c["merge"], "soft": c["soft"]}), &format!("soften {}", c["name"]));
    }
}
